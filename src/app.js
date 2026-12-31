// Keep one local connection per tab, including while background timers are throttled.
let session
window.addEventListener('pageshow', () => { if (!window.__TAURI__) session = new EventSource('/session') })
window.addEventListener('pagehide', () => session?.close())

const get = id => document.getElementById(id)
const file = get('file'), fa = get('fa'), en = get('en')
const run = get('run'), translateButton = get('translate'), copy = get('copy')
const statusLine = get('status')
const record = get('record')
const player = get('player')
const reviewMessage = 'با کلیک روی هر واژه به زمان آن بروید. پس از ویرایش متن، «ترجمه به انگلیسی» را بزنید.'

function controls(busy = false) {
  record.disabled = busy
  file.disabled = fa.readOnly = busy
  run.disabled = busy || !file.files.length
  translateButton.disabled = busy || !fa.value.trim()
  copy.disabled = busy || !en.value
}
function setPlayback(audio) {
  player.pause()
  setCues([])
  if (player.src) URL.revokeObjectURL(player.src)
  player.hidden = !audio
  if (audio) player.src = URL.createObjectURL(audio)
  else {
    player.removeAttribute('src')
    player.load()
  }
}

// Wrap the same 16 kHz mono float samples used for recognition in a seekable WAV.
function recordingWav(chunks) {
  const size = chunks.reduce((total, chunk) => total + chunk.byteLength, 0)
  return new Blob([
    'RIFF', new Uint32Array([36 + size]), 'WAVEfmt ', new Uint32Array([16]),
    new Uint16Array([3, 1]), new Uint32Array([16000, 64000]),
    new Uint16Array([4, 32]), 'data', new Uint32Array([size]), ...chunks
  ], {type: 'audio/wav'})
}

file.onchange = () => {
  setPlayback(file.files[0])
  statusLine.textContent = file.files.length ? 'فایل آماده است. برای شروع، «تبدیل به متن» را بزنید.' : 'یک فایل صوتی انتخاب کنید.'
  controls()
}
fa.oninput = () => {
  editCues()
  en.value = ''
  statusLine.textContent = 'برای ترجمهٔ متن ویرایش‌شده، «ترجمه به انگلیسی» را بزنید.'
  controls()
}
copy.onclick = async () => {
  try {
    await navigator.clipboard.writeText(en.value)
    statusLine.textContent = 'ترجمه کپی شد.'
  } catch {
    en.select()
    statusLine.textContent = 'برای کپی کردن Ctrl+C را بزنید.'
  }
}

async function startRecording() {
  player.pause()
  controls(true)
  statusLine.textContent = 'در حال آماده‌سازی تشخیص گفتار…'
  let stream, context, speech, mic, closed = false
  const chunks = []
  let sent = 0, draining = false, ended = false, workerReady = false
  const invoke = window.__TAURI__?.core.invoke
  const live = (action, audio = {}) => invoke('transcribe_chunk', audio, {
    headers: {'x-chunk': 'live-' + action}
  })
  function show(data) {
    if (closed) return
    if (data.error) return finish(data.error)
    if (fa.value !== data.text) fa.value = data.text
    if (data.words) setCues(data.words)
    if (data.final) finish(fa.value ? reviewMessage : 'گفتاری تشخیص داده نشد. دوباره ضبط کنید.')
  }
  function startWorker(replay) {
    speech = new Worker('worker.js')
    speech.onerror = e => finish(e.message || 'پردازش صدا انجام نشد.')
    speech.onmessage = ({data}) => {
      if (closed) return
      if (!data.ready) return show(data)
      workerReady = true
      if (!replay) return capture()
      // Include audio received while the worker loaded, without asking for permission again.
      for (const chunk of chunks) speech.postMessage({chunk})
      if (ended) speech.postMessage({chunk: null})
    }
    speech.postMessage({start: true})
  }
  async function drain() {
    if (draining || closed) return
    draining = true
    try {
      while (!closed && sent < chunks.length) {
        const data = await live(sent ? 'next' : 'first', chunks[sent].buffer)
        sent++
        if (data) show(data)
      }
      if (!closed && ended) {
        const data = sent && await live('end')
        if (!data?.text) throw Error('Empty live transcript')
        show({...data, final: true})
      }
    } catch (error) {
      if (closed) return
      console.warn('Retrying live recognition locally', error)
      live('cancel').catch(() => {})
      try { startWorker(true) } catch { finish('پردازش صدا انجام نشد.') }
    } finally {
      draining = false
    }
  }
  function release() {
    stream?.getTracks().forEach(track => track.stop())
    if (context && context.state !== 'closed') context.close()
    context = null
  }
  function finish(message) {
    if (closed) return
    closed = true
    if (!speech && !ended && (sent || draining)) live('cancel').catch(() => {})
    release()
    speech?.terminate()
    record.classList.remove('active')
    record.textContent = 'ضبط صدا'
    record.onclick = startRecording
    statusLine.textContent = message
    controls()
  }
  function stop() {
    record.disabled = true
    statusLine.textContent = 'در حال تکمیل متن فارسی…'
    stream.getTracks().forEach(track => track.stop())
    mic.port.postMessage('flush')
  }
  async function capture() {
    statusLine.textContent = 'در انتظار اجازهٔ دسترسی به میکروفون…'
    try {
      stream = await navigator.mediaDevices.getUserMedia({audio: true})
      if (closed) return release()
      mic = new AudioWorkletNode(context, 'microphone', {channelCount: 1, channelCountMode: 'explicit'})
      mic.onprocessorerror = () => finish('ضبط صدا انجام نشد. دوباره تلاش کنید.')
      mic.port.onmessage = ({data: chunk}) => {
        if (closed || ended) return
        if (chunk) chunks.push(chunk)
        else {
          ended = true
          if (chunks.length) setPlayback(recordingWav(chunks))
          release()
        }
        if (!speech) drain()
        else if (workerReady) speech.postMessage({chunk})
      }
      context.createMediaStreamSource(stream).connect(mic).connect(context.destination)
      stream.getAudioTracks()[0].onended = stop
      setPlayback(null)
      file.value = fa.value = en.value = ''
      record.disabled = false
      record.classList.add('active')
      record.textContent = 'توقف ضبط'
      record.onclick = stop
      statusLine.textContent = 'در حال ضبط… متن فارسی هم‌زمان نمایش داده می‌شود. پس از توقف ضبط می‌توانید متن را ویرایش کنید.'
    } catch (error) {
      finish(error.name === 'NotAllowedError'
        ? 'دسترسی به میکروفون را فعال کنید یا فایل صوتی انتخاب کنید.'
        : 'میکروفون را بررسی کنید یا فایل صوتی انتخاب کنید.')
    }
  }
  try {
    context = new AudioContext({sampleRate: 16000})
    await context.resume()
    await context.audioWorklet.addModule('microphone.js')
    if (invoke) await capture()
    else startWorker(false)
  } catch (error) {
    console.error(error)
    finish('ضبط صدا در دسترس نیست. یک فایل صوتی انتخاب کنید.')
  }
}
record.onclick = startRecording

async function transcribeDesktop(audio) {
  const samples = 5 * 16000
  for (let i = 0; i < audio.length; i += samples) {
    const end = Math.min(i + samples, audio.length)
    const last = end === audio.length
    const position = i === 0 ? (last ? 'only' : 'first') : (last ? 'last' : 'next')
    const chunk = audio.slice(i, end).buffer
    const result = await window.__TAURI__.core.invoke('transcribe_chunk', chunk, {
      headers: {'x-chunk': position}
    })
    statusLine.textContent = 'در حال تبدیل گفتار به متن… ' + Math.floor(100 * end / audio.length).toLocaleString('fa-IR') + '٪'
    if (last) return result
  }
}

async function processAudio(input) {
  controls(true)
  let worker
  function finish(message) {
    worker?.terminate()
    statusLine.textContent = message
    controls()
  }
  function review(data) {
    fa.value = data.text
    if (data.words) setCues(data.words)
    finish(reviewMessage)
  }
  function translated(english) {
    en.value = english
    finish('ترجمه آماده است. می‌توانید متن فارسی را ویرایش و دوباره ترجمه کنید.')
  }
  try {
    let audio
    if (input) {
      statusLine.textContent = 'در حال خواندن فایل صوتی…'
      const decoded = await new OfflineAudioContext(1, 1, 16000)
        .decodeAudioData(await input.arrayBuffer())
      if (decoded.numberOfChannels === 1) {
        audio = decoded.getChannelData(0)
      } else {
        const context = new OfflineAudioContext(1, decoded.length, 16000)
        const source = context.createBufferSource()
        source.buffer = decoded
        source.connect(context.destination)
        source.start()
        audio = (await context.startRendering()).getChannelData(0)
      }
      setCues([])
      fa.value = ''
    }
    en.value = ''
    statusLine.textContent = 'در حال آماده‌سازی مدل‌ها…'
    const text = fa.value.trim()
    if (!audio && window.__TAURI__) {
      statusLine.textContent = 'در حال ترجمه به انگلیسی…'
      try {
        const english = await window.__TAURI__.core.invoke('translate', {text})
        if (english) return translated(english)
      } catch {
        console.warn('Native translation unavailable, retrying in WebAssembly')
      }
    }
    if (audio && window.__TAURI__) {
      // Keep the original PCM for the worker if native recognition fails or finds no speech.
      try {
        const result = await transcribeDesktop(audio)
        if (result?.text) return review(result)
      } catch (error) {
        console.warn('Native transcription unavailable, retrying in WebAssembly', error)
      }
      statusLine.textContent = 'در حال بررسی دوبارهٔ صدا…'
    }
    worker = new Worker('worker.js')
    worker.onerror = e => finish(e.message || 'پردازش انجام نشد.')
    worker.onmessage = ({data}) => {
      if (data.error) return finish(data.error)
      if (data.status) statusLine.textContent = data.status
      if (data.text) return review(data)
      if (data.english) translated(data.english)
    }
    worker.postMessage({audio, text}, audio ? [audio.buffer] : [])
  } catch (error) {
    finish(error.name === 'EncodingError' ? 'فایل خوانده نشد. فرمت WAV یا MP3 را امتحان کنید.' : error.message)
  }
}
run.onclick = () => processAudio(file.files[0])
translateButton.onclick = () => processAudio()
