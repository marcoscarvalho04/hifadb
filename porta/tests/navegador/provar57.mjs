// Prova da spec 57 no navegador: Edge sem janela, dirigido pelo protocolo de depuração.
// Uso: node provar57.mjs <url> <token|demo> <proposito> <pasta de saída>
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [url, token, proposito, saida] = process.argv.slice(2);
const edge = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const perfil = mkdtempSync(join(tmpdir(), "edge-prova-"));
const porta = 9333;
const processo = spawn(edge, ["--headless=new", `--remote-debugging-port=${porta}`, `--user-data-dir=${perfil}`,
  "--window-size=1440,900", "--no-first-run", "about:blank"], { stdio: "ignore" });
const esperar = ms => new Promise(r => setTimeout(r, ms));
let alvos;
for (let i = 0; i < 50; i++) {
  try { alvos = await (await fetch(`http://127.0.0.1:${porta}/json`)).json(); if (alvos.some(a => a.type === "page")) break; } catch {}
  await esperar(200);
}
const pagina = alvos.find(a => a.type === "page");
const ws = new WebSocket(pagina.webSocketDebuggerUrl);
await new Promise(r => ws.addEventListener("open", r));
let n = 0; const pendentes = new Map(); const erros = [];
ws.addEventListener("message", ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pendentes.has(m.id)) { pendentes.get(m.id)(m); pendentes.delete(m.id); }
  if (m.method === "Runtime.exceptionThrown") erros.push(m.params.exceptionDetails.exception?.description);
  if (m.method === "Log.entryAdded" && m.params.entry.level === "error") erros.push(m.params.entry.text);
});
const cdp = (method, params = {}) => new Promise(r => { const id = ++n; pendentes.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
const avaliar = async expr => (await cdp("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true })).result?.result?.value;
const ate = async (expr, ms = 8000) => { const fim = Date.now() + ms; while (Date.now() < fim) { if (await avaliar(expr)) return true; await esperar(100); } return false; };
const foto = async nome => { const r = await cdp("Page.captureScreenshot", { format: "png" }); writeFileSync(join(saida, nome), Buffer.from(r.result.data, "base64")); };
const arvore = () => avaliar(`[...document.querySelectorAll('#arvore .no')].map(b => b.textContent.replace(/\\s+/g, ' ').trim())`);

await cdp("Runtime.enable"); await cdp("Log.enable"); await cdp("Page.enable");
await cdp("Page.navigate", { url: token === "demo" ? url + "?demo" : url });
await esperar(1500);
const relato = {};
if (token !== "demo") {
  await avaliar(`(() => { const f = document.getElementById('form-conexao');
    f.token.value = ${JSON.stringify(token)}; f.proposito.value = ${JSON.stringify(proposito)};
    f.requestSubmit(); })()`);
}
relato.C4_especies = await ate(`document.querySelector('[data-no="s:${token === "demo" ? "pessoa" : "deputado"}"]')`);
relato.C4_arvore = (await arvore()).filter(t => /^[a-z:_]+[\d.]+$/.test(t));
const especie = token === "demo" ? "pessoa" : "deputado";
await avaliar(`document.querySelector('[data-no="s:${especie}"]').click()`);
relato.C5_lista = await ate(`document.querySelectorAll('[data-no^="i:${especie}:"]').length > 0`);
relato.C5_primeiras = (await avaliar(`[...document.querySelectorAll('[data-no^="i:${especie}:"]')].slice(0, 5).map(b => b.textContent.replace(/\\s+/g, ' ').trim())`));
relato.C5_quantas = await avaliar(`document.querySelectorAll('[data-no^="i:${especie}:"]').length`);
await foto(`${token === "demo" ? "demo" : "camara"}-especies.png`);
if (token !== "demo") {
  relato.C6_mais = await avaliar(`!!document.querySelector('[data-no="m:deputado"]')`);
  await avaliar(`document.querySelector('[data-no="m:deputado"]').click()`);
  relato.C6_depois = await ate(`document.querySelectorAll('[data-no^="i:deputado:"]').length > 50`) &&
    await avaliar(`document.querySelectorAll('[data-no^="i:deputado:"]').length`);
  relato.C6_sem_repetir = await avaliar(`(() => { const ids = [...document.querySelectorAll('[data-no^="i:deputado:"]')].map(b => b.dataset.no); return new Set(ids).size === ids.length; })()`);
  await avaliar(`document.querySelector('[data-no="s:deputado"]').click()`);
  await avaliar(`document.querySelector('[data-no="s:fornecedor:pf"]').click()`);
  await ate(`document.querySelectorAll('[data-no^="i:fornecedor:pf:"]').length > 0`);
  relato.C8_pf = await avaliar(`[...document.querySelectorAll('[data-no^="i:fornecedor:pf:"]')].slice(0, 3).map(b => b.textContent.replace(/\\s+/g, ' ').trim())`);
  relato.C8_sem_texto_da_referencia = await avaliar(`![...document.querySelectorAll('#arvore .no')].some(b => b.textContent.includes('cofre:'))`);
  await foto("camara-fornecedor-pf.png");
}
await avaliar(`document.querySelector('[data-no^="i:${especie}:"]').click()`);
relato.C7_ficha = await ate(`[...document.querySelectorAll('.aba')].some(a => a.textContent.includes('Ficha'))`) &&
  await avaliar(`[...document.querySelectorAll('.aba')].map(a => a.textContent.trim()).join(' | ')`);
await esperar(1500);
await foto(`${token === "demo" ? "demo" : "camara"}-ficha.png`);
if (token !== "demo") {
  // C9: outro propósito, que o token não tem: as espécies vêm de novo, e a porta recusa.
  await avaliar(`(() => { const p = document.getElementById('proposito'); p.value = 'marketing'; p.dispatchEvent(new Event('change')); })()`);
  relato.C9_recarregou = await ate(`document.querySelector('[data-no="especies"]')?.closest('li').textContent.includes('não concedido')`);
  await avaliar(`(() => { const p = document.getElementById('proposito'); p.value = ${JSON.stringify(proposito)}; p.dispatchEvent(new Event('change')); })()`);
  relato.C9_voltou = await ate(`document.querySelector('[data-no="s:deputado"]')`);
}
relato.erros_no_console = erros;
console.log(JSON.stringify(relato, null, 2));
ws.close(); processo.kill();
