import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

// M1 启动页：唯一入口「打开远控」。R7 白名单解析在 Rust 侧（resolve_remote_url），
// 解析通过后由前端导航到官方托管页面；登录、配对、bridge 全部由页面自行完成。
const DEFAULT_REMOTE_URL = "https://zcode.z.ai/remote/v4";

type Phase = "idle" | "opening" | "error";

function App() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [errorText, setErrorText] = useState("");

  async function openRemote() {
    setPhase("opening");
    setErrorText("");
    try {
      const resolved = await invoke<string>("resolve_remote_url", {
        raw: DEFAULT_REMOTE_URL,
      });
      // 单 webview 导航（M0 Spike (a)：Android 无法创建第二个窗口）。
      // 导航后启动页在 WebView 历史里：iOS 侧边手势可返回；Android 返回键退出 App（M5 再拦截）。
      window.location.href = resolved;
    } catch (e) {
      setPhase("error");
      setErrorText(errorCopy(String(e)));
    }
  }

  return (
    <main className="launcher">
      <img className="logo" src="/zencode-icon.png" alt="ZenCode" />
      <h1 className="title">ZenCode 远程控制</h1>
      <p className="subtitle">在电脑端登录 ZenCode 并打开远程控制，然后在手机上连接它。</p>

      {phase === "error" ? (
        <div className="panel error">
          <p>{errorText}</p>
          <button className="primary" onClick={() => setPhase("idle")}>
            重试
          </button>
        </div>
      ) : phase === "opening" ? (
        <div className="panel">
          <p>正在打开远程控制…</p>
        </div>
      ) : (
        <button className="primary" onClick={openRemote}>
          打开远程控制
        </button>
      )}

      <p className="hint">需要与电脑端登录同一账号（Z.AI 或 BigModel）。</p>
    </main>
  );
}

function errorCopy(code: string): string {
  if (code.includes("EMPTY_INPUT")) return "链接为空。";
  if (code.includes("NOT_REMOTE_URL"))
    return "这不是 ZenCode 远控链接。请在电脑端打开远程控制后，用扫码或复制链接进入。";
  return "打开失败，请重试。";
}

export default App;
