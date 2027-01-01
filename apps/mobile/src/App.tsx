import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { scan, Format, type Scanned } from "@tauri-apps/plugin-barcode-scanner";
import "./App.css";

// M1/M2 启动页。R7 白名单解析在 Rust 侧（resolve_remote_url）；
// 扫码与粘贴最终都走同一 resolver。导航用单 webview location（M0 Spike (a)）。
const DEFAULT_REMOTE_URL = "https://zcode.z.ai/remote/v4";

type Phase = "idle" | "opening" | "scanning" | "error";

function App() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [errorText, setErrorText] = useState("");
  const [pasteInput, setPasteInput] = useState("");

  // 返回 true = 已发起导航；false = 解析失败（已设置错误文案）
  async function navigateResolved(raw: string): Promise<boolean> {
    try {
      const resolved = await invoke<string>("resolve_remote_url", { raw });
      // 导航进远控页前启动前台保活：切后台后进程不冻结、网络不收紧，
      // 回前台时页面 replayable 秒级恢复甚至连接未断。失败不阻断导航。
      try {
        await invoke("plugin:mobile-keepalive|keepalive_start");
      } catch (keepaliveError) {
        console.warn("keepalive_start failed", keepaliveError);
      }
      window.location.href = resolved;
      return true;
    } catch (e) {
      setErrorText(errorCopy(String(e)));
      return false;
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

  return (
    <main className="launcher">
      <img className="logo" src="/zencode-icon.png" alt="ZenCode" />
      <h1 className="title">ZenCode 远程控制</h1>
      <p className="subtitle">扫码连接电脑端已打开的远程控制，或登录后从设备列表选择。</p>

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

      <p className="hint">需要与电脑端登录同一账号（Z.AI 或 BigModel）。</p>
    </main>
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
