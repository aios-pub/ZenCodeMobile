import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import "./App.css";

// M4 启动页：账号保险箱（R2/R3）+ 电脑总览（R4：按账号拉 relay 设备）+ 快速连接。
// 扫码先归属判定（plan_scan_target），命中即切槽位直连（00 图 3）。
const DEFAULT_REMOTE_URL = "https://zcode.z.ai/remote/v4";

type AccountView = {
  id: string;
  provider: string;
  display_name: string;
  jwt_exp: number;
};

type VaultView = {
  accounts: AccountView[];
  current: string | null;
};

type DeviceView = {
  sid: string;
  mid: string;
  name: string;
  platform: string;
  version: string;
  online: boolean;
};

type AccountOverview = {
  account_id: string;
  display_name: string;
  error: string | null;
  devices: DeviceView[];
};

type ScanPlanView = {
  status: string;
  account_id: string | null;
  url: string | null;
  errors: string[];
};

// 检查更新（07 任务 8，2027-01-02 增补）：Rust check_update 的响应
type UpdateInfo = {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  download_url: string | null;
  release_url: string;
  notes: string;
};

type Phase = "idle" | "opening" | "scanning" | "error";

// 真机定位（2027-01-01，R8 安全：不含 token；name 参数丢弃；sid 只取前 8 位）
function scanDebugPrefix(content: string): string {
  try {
    const u = new URL(content);
    const sid = u.searchParams.get("sid") || "";
    return `${u.host}${u.pathname}${sid ? ` sid=${sid.slice(0, 8)}…` : ""}`;
  } catch {
    return content.slice(0, 40);
  }
}

// Android 13+ 通知运行时授权：整个会话只申请一次（拒绝后静默，服务仍工作）
let notificationPermissionRequested = false;
async function requestNotificationPermissionOnce() {
  if (notificationPermissionRequested) return;
  notificationPermissionRequested = true;
  try {
    await invoke("plugin:mobile-keepalive|request_notification_permission");
  } catch (e) {
    console.warn("notification permission request failed", e);
  }
}

// 真机踩坑（2027-01-01）：app 命令 reject 的是字符串，而 Android 插件
// （Kotlin Invoke.reject）reject 的是 { code, message } 形态的对象，
// String(e) 会得到 "[object Object]"——取消识别（含 "cancel" 判断）与
// 权限文案匹配全部失效，设备上只能看到乱码错误。统一在此取可读文本。
function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  if (e && typeof e === "object") {
    const o = e as { message?: unknown; code?: unknown };
    if (typeof o.message === "string" && o.message) return o.message;
    if (typeof o.code === "string" && o.code) return o.code;
    try {
      return JSON.stringify(e);
    } catch {
      return String(e);
    }
  }
  return String(e);
}

function App() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [errorText, setErrorText] = useState("");
  const [statusText, setStatusText] = useState("正在打开远程控制…");
  // 启动页常驻脚注：上次扫码走到了哪一步（真机定位用，替代静默）
  const [lastScan, setLastScan] = useState("");
  // 导航看门狗句柄：connect_* 成功返回或 location.href 赋值后，若页面导航成功，
  // 整个 JS 上下文随页面替换销毁，定时器自然消失；定时器仍触发 = 导航从未发生
  // （真机"扫码后无响应"的唯一静默路径），显式落错误面板定位（2027-01-01）。
  const watchdogTimer = useRef<number | undefined>(undefined);
  const [pasteInput, setPasteInput] = useState("");
  const [vault, setVault] = useState<VaultView>({ accounts: [], current: null });
  const [overview, setOverview] = useState<AccountOverview[] | null>(null);
  const [overviewLoading, setOverviewLoading] = useState(false);
  // 检查更新：手动触发、结果内联展示（00 范围增补：不自动检查）
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updatePhase, setUpdatePhase] = useState<"idle" | "checking" | "done" | "error">("idle");
  const [updateStatus, setUpdateStatus] = useState("");

  const refreshVault = useCallback(async () => {
    try {
      setVault(await invoke<VaultView>("vault_list"));
    } catch (e) {
      console.warn("vault_list failed", e);
    }
  }, []);

  const fetchOverview = useCallback(async () => {
    if (vault.accounts.length === 0) return;
    setOverviewLoading(true);
    try {
      setOverview(await invoke<AccountOverview[]>("overview_fetch"));
    } catch (e) {
      console.warn("overview_fetch failed", e);
    } finally {
      setOverviewLoading(false);
    }
  }, [vault.accounts.length]);

  useEffect(() => {
    // 挂载期经 Tauri IPC 拉初始数据：setState 在 await 之后异步发生，
    // 非同步 setState 触发的级联渲染场景（react-hooks v6 规则误报面），定向豁免。
    // eslint-disable-next-line react-hooks/set-state-in-effect
    refreshVault();
  }, [refreshVault]);

  useEffect(() => {
    // M5 deep link：归属判定未命中 / 需重登时，Rust 侧回启动页并推送状态
    const unlisten = listen("deep-link-status", (event) => {
      const plan = event.payload as ScanPlanView;
      try {
        localStorage.setItem("last-deeplink-status", JSON.stringify(plan));
      } catch (storageError) {
        console.warn(storageError);
      }
      if (plan.status === "unknown_account") {
        setPhase("idle");
        setPhase("error");
        setErrorText("扫码的电脑不属于已添加的账号。请先添加它的账号，再重新扫码。");
      } else if (plan.status === "reauth") {
        setPhase("idle");
        setPhase("error");
        setErrorText("有账号需要重新登录才能确认扫码归属。");
      } else {
        setPhase("idle");
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    // 同上：异步 IPC 拉取后 setState，非同步级联场景，定向豁免。
    // eslint-disable-next-line react-hooks/set-state-in-effect
    fetchOverview();
  }, [fetchOverview]);

  useEffect(() => {
    // R4 刷新触发：回前台拉一次，不轮询
    const onVisible = () => {
      if (document.visibilityState === "visible") fetchOverview();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, [fetchOverview]);

  // 导航看门狗：见上方注释。重试入口要清掉旧定时器，避免误报。
  function clearNavigationWatchdog() {
    if (watchdogTimer.current !== undefined) {
      window.clearTimeout(watchdogTimer.current);
      watchdogTimer.current = undefined;
    }
  }
  function armNavigationWatchdog() {
    clearNavigationWatchdog();
    watchdogTimer.current = window.setTimeout(() => {
      watchdogTimer.current = undefined;
      setPhase("error");
      setErrorText("页面没有跳转（仍在启动页）。请再试一次；若复现请把此提示反馈给开发者。");
    }, 8000);
  }

  // 返回 true = 已发起导航；false = 解析失败（已设置错误文案）
  async function navigateResolved(raw: string): Promise<boolean> {
    try {
      const resolved = await invoke<string>("resolve_remote_url", { raw });
      await startKeepalive();
      armNavigationWatchdog();
      // 导航赋值是本函数的唯一目的（react-hooks/immutability 对 window 属性赋值的规则豁免）
      // eslint-disable-next-line react-hooks/immutability
      window.location.href = resolved;
      return true;
    } catch (e) {
      setErrorText(errorCopy(errText(e)));
      return false;
    }
  }

  async function startKeepalive() {
    await requestNotificationPermissionOnce();
    try {
      await invoke("plugin:mobile-keepalive|keepalive_start");
    } catch (e) {
      console.warn("keepalive_start failed", e);
    }
  }

  async function openRemote() {
    setPhase("opening");
    setStatusText("正在打开远程控制…");
    if (await navigateResolved(DEFAULT_REMOTE_URL)) return;
    setPhase("error");
  }

  // 设备行连接：Rust connect_device 会再次过白名单并应用槽位
  async function connectDevice(accountId: string, targetUrl: string) {
    setPhase("opening");
    setStatusText("正在打开远程控制…");
    await startKeepalive();
    try {
      await invoke("connect_device", {
        accountId,
        targetUrl,
      });
      armNavigationWatchdog();
      return;
    } catch (e) {
      setPhase("error");
      setErrorText(`连接失败：${errText(e)}`);
    }
  }

  function deviceUrl(device: DeviceView): string {
    const params = new URLSearchParams({
      app_version: "4.2.0",
      sid: device.sid,
      mid: device.mid,
      name: device.name,
    });
    return `https://zcode.z.ai/remote/v4?${params.toString()}`;
  }

  async function startScan() {
    setPhase("scanning");
    // 先显式申请相机权限（系统弹窗）；拒绝则给引导文案，不进取景
    try {
      const perm = await invoke<{ granted?: boolean }>(
        "plugin:mobile-scanner|request_camera_permission",
      );
      if (perm?.granted === false) {
        setPhase("error");
        setErrorText("需要相机权限才能扫码。请在系统设置中允许 ZenCode 使用相机，或改用粘贴链接。");
        return;
      }
    } catch (e) {
      console.warn("camera permission request failed", e);
    }
    let scanned: { content?: string } | undefined;
    try {
      scanned = await invoke<{ content: string }>("plugin:mobile-scanner|scan");
    } catch (e) {
      const detail = errText(e);
      if (detail.toLowerCase().includes("cancel")) {
        setLastScan("上次扫码：已取消");
        setPhase("idle");
        return;
      }
      setPhase("error");
      setErrorText(scanErrorCopy(detail));
      return;
    }
    if (!scanned?.content) {
      // 真机定位（2027-01-01）：空内容此前静默回 idle，表现为"无响应"；显式可见
      setPhase("error");
      setErrorText("扫码返回了空内容，请重试。");
      return;
    }
    const prefix = scanDebugPrefix(scanned.content);
    console.log(`[scan] resolved: ${prefix}`);
    setLastScan(`上次扫码：已识别（${prefix}）`);
    setStatusText("已识别，正在处理…");
    setPhase("opening");
    await handleScannedContent(scanned.content);
  }

  async function handleScannedContent(content: string) {
    const hasSid = /[?&]sid=/.test(content) || content.startsWith("zencode://remote?");
    if (!hasSid || vault.accounts.length === 0) {
      // 无 sid（设备列表路径）或还没有任何账号：交给官方页面处理
      if (await navigateResolved(content)) return;
      setPhase("error");
      return;
    }
    setPhase("opening");
    setStatusText("正在判定账号归属…");
    try {
      const plan = await invoke<ScanPlanView>("plan_scan_target", { raw: content });
      console.log(`[scan] plan: ${plan.status}${plan.errors.length ? ` errors=${plan.errors.join(";")}` : ""}`);
      setLastScan(`上次扫码：归属判定 = ${plan.status}${plan.errors.length ? `（${plan.errors.join("；").slice(0, 80)}）` : ""}`);
      const detail = plan.errors.join("；").slice(0, 120);
      switch (plan.status) {
        case "connect":
        case "offline": {
          // offline 也导航：由官方页面呈现离线失败页与「选择其他设备」
          if (plan.account_id && plan.url) {
            setStatusText("正在打开远程控制…");
            await startKeepalive();
            await invoke("connect_device", {
              accountId: plan.account_id,
              targetUrl: plan.url,
            });
            armNavigationWatchdog();
            return;
          }
          setPhase("error");
          setErrorText("归属判定结果无效。");
          return;
        }
        case "unknown_account":
          setPhase("error");
          setErrorText(
            `这台电脑不属于已添加的账号。请先在对应电脑登录并开启远程控制，或添加它的账号。${detail ? `（${detail}）` : ""}`,
          );
          return;
        case "reauth":
          setPhase("error");
          setErrorText(`有账号需要重新登录才能确认扫码归属。请在账号区重新登录后再扫码。${detail ? `（${detail}）` : ""}`);
          return;
        case "open_list": {
          // 无 sid：以当前槽位打开设备列表
          if (plan.url && (await navigateResolved(plan.url))) return;
          setPhase("error");
          setErrorText(`打开失败，请重试。（${plan.url || "no-url"}）`);
          return;
        }
        default:
          if (await navigateResolved(content)) return;
          setPhase("error");
      }
    } catch (e) {
      setPhase("error");
      setErrorText(`归属判定失败：${errText(e)}`);
    }
  }

  async function openPasted() {
    const raw = pasteInput.trim();
    if (!raw) return;
    await handleScannedContent(raw);
  }

  async function addAccount() {
    setPhase("opening");
    setStatusText("正在打开远程控制…");
    await startKeepalive();
    try {
      await invoke("add_account");
      armNavigationWatchdog();
      return;
    } catch (e) {
      setPhase("error");
      setErrorText(`添加账号失败：${errText(e)}`);
    }
  }

  async function connectAccount(id: string) {
    setPhase("opening");
    setStatusText("正在打开远程控制…");
    await startKeepalive();
    try {
      await invoke("connect_account", { id });
      armNavigationWatchdog();
      return;
    } catch (e) {
      setPhase("error");
      setErrorText(`切换账号失败：${errText(e)}`);
    }
  }

  async function removeAccount(id: string, name: string) {
    if (!window.confirm(`移除账号「${name}」？只清除本机记录，不影响电脑端登录。`)) return;
    try {
      setVault(await invoke<VaultView>("vault_remove", { id }));
      setOverview(null);
    } catch (e) {
      console.warn("vault_remove failed", e);
    }
  }

  // 检查更新：GitHub Releases latest 与当前版本比对（Rust check_update）。
  // 失败如实报错不误报；有更新时给出下载入口，不自动下载（00 范围增补）。
  async function runUpdateCheck() {
    setUpdatePhase("checking");
    setUpdateStatus("");
    try {
      const info = await invoke<UpdateInfo>("check_update");
      setUpdate(info);
      setUpdatePhase("done");
      setUpdateStatus(
        info.has_update
          ? `发现新版本 ${info.latest_version}（当前 ${info.current_version}）`
          : `当前已是最新（${info.current_version}）`,
      );
    } catch (e) {
      setUpdatePhase("error");
      setUpdateStatus(updateErrorCopy(errText(e)));
    }
  }

  // 下载更新：跳系统浏览器直取 APK（优先非 debug aarch64 直链，缺失回退 release 页）；
  // 固定签名覆盖安装，账号保险箱保留（07：升级安装验收项）。
  async function openUpdateDownload() {
    if (!update) return;
    try {
      await openUrl(update.download_url ?? update.release_url);
      setUpdateStatus("已在浏览器开始下载；完成后安装 APK 即完成升级，账号与数据保留。");
    } catch (e) {
      console.warn("openUrl failed", e);
      setUpdateStatus(`无法打开浏览器，请手动访问：${update.release_url}`);
    }
  }

  const hasAccounts = vault.accounts.length > 0;

  return (
    <main className="launcher">
      <img className="logo" src="/zencode-icon.png" alt="ZenCode" />
      <h1 className="title">ZenCode 远程控制</h1>

        {phase === "error" ? (
        <div className="panel error">
          <p>{errorText}</p>
          <button
            className="ghost"
            onClick={() => {
              clearNavigationWatchdog();
              setPhase("idle");
            }}
          >
            返回重试
          </button>
        </div>
      ) : phase === "scanning" ? (
        <div className="panel">
          <p>正在启动相机…</p>
        </div>
      ) : phase === "opening" ? (
        <div className="panel">
          <p>{statusText}</p>
        </div>
      ) : (
        <>
          {hasAccounts && <p className="section-label">账号</p>}
          {vault.accounts.map((account) => (
            <AccountRow
              key={account.id}
              account={account}
              current={vault.current === account.id}
              onConnect={() => connectAccount(account.id)}
              onRemove={() => removeAccount(account.id, account.display_name)}
            />
          ))}
          <button className="secondary add-account" onClick={addAccount}>
            ＋ 添加账号
          </button>

          {hasAccounts && (
            <>
              <p className="section-label">
                电脑
                <button className="refresh" onClick={fetchOverview}>
                  {overviewLoading ? "刷新中…" : "刷新"}
                </button>
              </p>
              {!overview && overviewLoading && (
                <div className="panel">
                  <p>正在加载设备…</p>
                </div>
              )}
              {overview &&
                overview.map((group) => (
                  <div key={group.account_id} className="overview-group">
                    {group.error && (
                      <div className="panel error">
                        <p>
                          {group.display_name}：
                          {group.error === "REAUTH_REQUIRED"
                            ? "需要重新登录"
                            : group.error === "RELAY_UNREACHABLE"
                              ? "无法连接服务"
                              : group.error}
                        </p>
                      </div>
                    )}
                    {!group.error && group.devices.length === 0 && (
                      <div className="panel">
                        <p>{group.display_name}：暂无设备。在电脑端开启远程控制后刷新。</p>
                      </div>
                    )}
                    {!group.error &&
                      group.devices.map((device) => (
                        <button
                          key={device.sid}
                          className={`device-row ${device.online ? "" : "device-offline"}`}
                          onClick={() => connectDevice(group.account_id, deviceUrl(device))}
                        >
                          <span className="account-meta">
                            <span className="device-name">
                              {device.name || "未命名设备"}
                              {device.online && <span className="dot-online" />}
                            </span>
                            <span className="account-provider">
                              {device.online
                                ? `${device.platform || "未知平台"}${device.version ? ` · ZenCode ${device.version}` : ""}`
                                : "离线"}
                            </span>
                          </span>
                        </button>
                      ))}
                </div>
              ))}
            </>
          )}

          <p className="section-label">快速连接{vault.current ? "（当前账号）" : ""}</p>
          <button className="primary" onClick={startScan}>
            扫码连接
          </button>
          <button className="secondary" onClick={openRemote}>
            打开远程控制（设备列表）
          </button>
          <div className="paste-row">
            <input
              className="paste-input"
              type="text"
              placeholder="或粘贴远控链接 https://zcode.z.ai/remote/v4?…"
              value={pasteInput}
              onChange={(e) => setPasteInput(e.target.value)}
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
            />
            <button
              className="ghost"
              onClick={openPasted}
              disabled={pasteInput.trim().length === 0}
            >
              打开
            </button>
          </div>
        </>
      )}

      {lastScan && (
        <p className="hint scan-note">{lastScan}</p>
      )}
      <p className="hint">与电脑端登录同一账号（Z.AI 或 BigModel）。</p>

      {/* 检查更新：手动触发、内联结果（07 任务 8）；phase 为 error 时状态行给原因 */}
      <div className="update-row">
        <button
          className="refresh"
          onClick={runUpdateCheck}
          disabled={updatePhase === "checking"}
        >
          {updatePhase === "checking" ? "正在检查更新…" : "检查更新"}
        </button>
        {updateStatus && <span className="update-status">{updateStatus}</span>}
      </div>
      {updatePhase === "done" && update?.has_update && (
        <>
          <button className="secondary update-download" onClick={openUpdateDownload}>
            下载新版本 {update.latest_version}
          </button>
          {update.notes && <p className="hint">{update.notes}</p>}
        </>
      )}
    </main>
  );
}

function AccountRow({
  account,
  current,
  onConnect,
  onRemove,
}: {
  account: AccountView;
  current: boolean;
  onConnect: () => void;
  onRemove: () => void;
}) {
  // 有效期徽章的"当前时间"按渲染时刻取：账号行随会话短生命周期重建，
  // 不订阅时钟（react-hooks/purity 对渲染期取时的规则豁免，依据如上）。
  // eslint-disable-next-line react-hooks/purity
  const now = Math.floor(Date.now() / 1000);
  const expired = account.jwt_exp > 0 && account.jwt_exp <= now;
  const expiringSoon = !expired && account.jwt_exp > 0 && account.jwt_exp - now < 7 * 86400;
  const badge = expired
    ? { text: "需重新登录", cls: "badge-expired" }
    : expiringSoon
      ? { text: "即将过期", cls: "badge-soon" }
      : null;

  return (
    <div className={`account-row ${expired ? "account-expired" : ""}`}>
      <button className="account-main" onClick={onConnect}>
        <span className="avatar">{account.display_name.slice(0, 1)}</span>
        <span className="account-meta">
          <span className="account-name">
            {account.display_name}
            {current && <span className="badge badge-current">当前</span>}
            {badge && <span className={`badge ${badge.cls}`}>{badge.text}</span>}
          </span>
          <span className="account-provider">{account.provider}</span>
        </span>
      </button>
      <button
        className="account-remove"
        aria-label={`移除 ${account.display_name}`}
        onClick={(e) => {
          e.stopPropagation();
          onRemove();
        }}
      >
        ✕
      </button>
    </div>
  );
}

function errorCopy(code: string): string {
  if (code.includes("EMPTY_INPUT")) return "链接为空。";
  if (code.includes("LEGACY_REMOTE_URL"))
    return "这是旧版远控链接。请在电脑端重新打开远程控制弹窗，扫码或复制新链接。";
  if (code.includes("NOT_REMOTE_URL"))
    return "这不是 ZenCode 远控链接。请在电脑端打开远程控制后扫码或复制链接。";
  return `打开失败，请重试。（${code.slice(0, 60)}）`;
}

function scanErrorCopy(detail: string): string {
  const lower = detail.toLowerCase();
  if (lower.includes("camera-permission-required") || lower.includes("permission") || lower.includes("camera"))
    return "需要相机权限才能扫码。请在系统设置中允许 ZenCode 使用相机，或改用粘贴链接。";
  return `扫码失败，请重试或改用粘贴链接。（${detail.slice(0, 60)}）`;
}

// check_update 的错误码是状态码级别（R8：响应体不透出），这里给可读文案
function updateErrorCopy(code: string): string {
  if (code.includes("NETWORK")) return "无法连接 GitHub，请检查网络后重试。";
  if (code.includes("HTTP_403")) return "GitHub 请求被限流，请稍后再试。";
  if (code.includes("HTTP_404")) return "还没有发布过版本，无法检查更新。";
  if (code.includes("BAD_RESPONSE")) return "更新信息解析失败，请稍后再试。";
  return `检查更新失败，请稍后再试。（${code.slice(0, 60)}）`;
}

export default App;
