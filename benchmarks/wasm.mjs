import { readFileSync } from 'node:fs'
import { setTimeout as delay } from 'node:timers/promises'

const texts = readFileSync('inputs.txt', 'utf8').trim().split(/\r?\n/)
const paced = process.argv[2] === 'real'
const pcm = readFileSync(paced ? 'real.f32' : 'speech.f32').toString('base64')
let target
for (let i = 0; i < 80 && !target; i++) {
  await delay(250)
  try {
    const pages = await (await fetch('http://127.0.0.1:39721/json')).json()
    target = pages.find(t => t.type === 'page' && t.url === 'https://tauri.localhost/index.html')
  } catch {}
}
if (!target) throw Error('Isolated translator window unavailable')
const ws = new WebSocket(target.webSocketDebuggerUrl)
await new Promise(resolve => { ws.onopen = resolve })
let id = 0
function evaluate(expression) {
  return new Promise((resolve, reject) => {
    ws.onmessage = event => {
      const msg = JSON.parse(event.data)
      if (msg.id !== id) return
      if (msg.error || msg.result.exceptionDetails) reject(Error(JSON.stringify(msg)))
      else resolve(msg.result.result.value)
    }
    ws.send(JSON.stringify({id: ++id, method:'Runtime.evaluate', params:{expression, returnByValue:true, awaitPromise:true}}))
  })
}
function measure(key, text, paced) {
  return new Promise((resolve, reject) => {
    const start = performance.now()
    const worker = new Worker('worker.js')
    let init, partials = 0
    worker.onerror = e => reject(Error(e.message))
    worker.onmessage = async ({data}) => {
      if (data.error) return reject(Error(data.error))
      if (data.status) return
      if (data.ready) {
        init = performance.now() - start
        for (let i = 0; i < window.pcm.length; i += 2048) {
          const chunk = window.pcm.slice(i, i + 2048)
          if (paced) {
            const wait = start + init + (i + chunk.length) / 16 - performance.now()
            if (wait > 0) await new Promise(r => setTimeout(r, wait))
          }
          worker.postMessage({chunk}, [chunk.buffer])
        }
        worker.postMessage({chunk:null})
        return
      }
      if (data.final === false) { partials++; return }
      const total = performance.now() - start
      worker.terminate()
      resolve({case:key, init, total, partials, text:data.english,
        words:data.words?.map(w => [w.text,w.start,w.end,!!w.join])})
    }
    if (key === 'file') {
      const audio = window.pcm.slice()
      worker.postMessage({audio}, [audio.buffer])
    } else worker.postMessage(key === 'live' ? {start:true} : {text})
  })
}
try {
  await evaluate(`window.pcm=new Float32Array(Uint8Array.fromBase64('${pcm}').buffer);true`)
  for (let round = 0; round < (paced ? 1 : 6); round++) {
    for (const [key,text] of [...(paced ? [] : texts).map((t,i)=>['text'+i,t]), ['file'], ['live']]) {
      const result = await evaluate(`(${measure})(${JSON.stringify(key)},${JSON.stringify(text)},${paced})`)
      console.log(JSON.stringify({round,...result}))
    }
  }
} finally { ws.close() }
