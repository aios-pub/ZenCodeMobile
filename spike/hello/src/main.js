const { invoke } = window.__TAURI__.core;

let greetInputEl;
let greetMsgEl;

async function greet() {
  // Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
  greetMsgEl.textContent = await invoke("greet", { name: greetInputEl.value });
}

window.addEventListener("DOMContentLoaded", () => {
  greetInputEl = document.querySelector("#greet-input");
  greetMsgEl = document.querySelector("#greet-msg");
  document.querySelector("#greet-form").addEventListener("submit", (e) => {
    e.preventDefault();
    greet();
  });
  // M0 spike (a)：页面加载即触发多窗口探测，结果直接渲染到 #greet-msg，截图取证。
  invoke("greet", { name: "spike" })
    .then((r) => {
      greetMsgEl.textContent = r;
    })
    .catch((e) => {
      greetMsgEl.textContent = `invoke-error:${e}`;
    });
});
