import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { scan, Format, type Scanned } from "@tauri-apps/plugin-barcode-scanner";
import "./App.css";

// M3 启动页：账号保险箱（R2/R3）+ 快速连接（M2 三入口，走当前槽位）。
// R7 白名单解析在 Rust（resolve_remote_url）；捕获/应用/清空槽位由 Rust 状态机完成。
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

type Phase = "idle" | "opening" | "scanning" | "error";

function App() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [errorText, setErrorText] = useState("");
  const [pasteInput, setPasteInput] = useState("");
  const [vault, setVault] = useState<VaultView>({ accounts: [], current: null });

  useEffect(() => {
    refreshVault();
  }, []);

  async function refreshVault() {
    try {
      setVault(await invoke<VaultView>("vault_list"));
    } catch (e) {
      console.warn("vault_list failed", e);
    }
  }

  // 返回 true = 已发起导航；false = 解析失败（已设置错误文案）
  async function navigateResolved(raw: string): Promise<boolean> {
    try {
      const resolved = await invoke<string>("resolve_remote_url", { raw });
      await startKeepalive();
      window.location.href = resolved;
      return true;
    } catch (e) {
      setErrorText(errorCopy(String(e)));
      return false;
    }
  }

  async function startKeepalive() {
    // 前台保活（R2 附带）：切后台不冻结进程、不断网；失败不阻断导航。
    try {
      await invoke("plugin:mobile-keepalive|keepalive_start");
    } catch (e) {
      console.warn("keepalive_start failed", e);
    }
  }

  async function openRemote() {
    setPhase("opening");
    if (await navigateResolved(DEFAULT_REMOTE_URL)) return;
    setPhase("error");
  }

  async function startScan() {
    setPhase("scanning");
    let scanned: Scanned;
    try {
      scanned = await scan({ formats: [Format.QRCode] });
    } catch (e) {
      if (String(e).toLowerCase().includes("cancel")) {
        setPhase("idle");
        return;
      }
      setPhase("error");
      setErrorText(scanErrorCopy(String(e)));
      return;
    }
    if (!scanned?.content) {
      setPhase("idle");
      return;
    }
    if (await navigateResolved(scanned.content)) return;
    setPhase("error");
  }

  async function openPasted() {
    const raw = pasteInput.trim();
    if (!raw) return;
    setPhase("opening");
    if (await navigateResolved(raw)) return;
    setPhase("error");
  }

  async function addAccount() {
    setPhase("opening");
    await startKeepalive();
    try {
      // Rust 状态机：导航远控页 → 清空槽位 → 登录门禁；登录后自动捕获新账号
      await invoke("add_account");
      return;
    } catch (e) {
      setPhase("error");
      setErrorText(`添加账号失败：${String(e)}`);
    }
  }

  async function connectAccount(id: string) {
    setPhase("opening");
    await startKeepalive();
    try {
      // Rust 状态机：应用该账号槽位 → 以其会话进入远控页
      await invoke("connect_account", { id });
      return;
    } catch (e) {
      setPhase("error");
      setErrorText(`切换账号失败：${String(e)}`);
    }
  }

  async function removeAccount(id: string, name: string) {
    if (!window.confirm(`移除账号「${name}」？只清除本机记录，不影响电脑端登录。`)) return;
    try {
      setVault(await invoke<VaultView>("vault_remove", { id }));
    } catch (e) {
      console.warn("vault_remove failed", e);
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
          <button className="ghost" onClick={() => setPhase("idle")}>
            返回重试
          </button>
        </div>
      ) : phase === "scanning" ? (
        <div className="panel">
          <p>正在启动相机…</p>
        </div>
      ) : phase === "opening" ? (
        <div className="panel">
          <p>正在打开远程控制…</p>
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

      <p className="hint">与电脑端登录同一账号（Z.AI 或 BigModel）。</p>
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
  return "打开失败，请重试。";
}

function scanErrorCopy(detail: string): string {
  const lower = detail.toLowerCase();
  if (lower.includes("permission") || lower.includes("camera"))
    return "需要相机权限才能扫码。请在系统设置中允许 ZenCode 使用相机，或改用粘贴链接。";
  return "扫码失败，请重试或改用粘贴链接。";
}

export default App;
