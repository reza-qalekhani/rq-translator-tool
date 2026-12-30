async function read(file) {
  const response = await fetch('models/' + file)
  if (!response.ok) throw Error('فایل محلی پیدا نشد: ' + file)
  if (!file.endsWith('.gz')) return response.arrayBuffer()
  return new Response(response.body.pipeThrough(new DecompressionStream('gzip'))).bytes()
}

async function runtime(name) {
  const {instance} = await WebAssembly.instantiate(await read(name + '.wasm'),
    {env: {now: () => performance.now() / 1000}})
  const api = instance.exports
  const allocate = api[name + '_alloc']
  const release = api[name + '_dealloc']
  const bytes = () => new Uint8Array(api.memory.buffer)
  function string(p) {
    if (!p) return ''
    const data = bytes()
    return new TextDecoder().decode(data.subarray(p, data.indexOf(0, p)))
  }
  function put(data) {
    const p = allocate(data.byteLength)
    if (!p) throw Error('حافظه کافی نیست')
    bytes().set(new Uint8Array(data.buffer, data.byteOffset, data.byteLength), p)
    return [p, data.byteLength]
  }
  const error = allocate(512)
  async function load(fn, files, ...args) {
    const buffers = []
    for (const file of files) buffers.push(put(await read(file + '.gz')))
    bytes()[error] = 0
    const handle = fn(...args, ...buffers.flat(), error, 512)
    for (const buffer of buffers) release(...buffer)
    if (!handle) throw Error(string(error) || 'مدل بارگذاری نشد')
    return handle
  }
  return {api, load, put, release, string}
}

async function recognizer() {
  const {api, load, put, release, string} = await runtime('tinyasr')
  const model = await load(api.tinyasr_load, ['fa.tzf', 'silero_vad.onnx'])
  const [lang] = put(new TextEncoder().encode('fa\0'))
  return {api, load, put, release, string, model, lang}
}

async function transcribe(audio) {
  const {api, load, put, release, string, model, lang} = await recognizer()
  const file = await load(api.tinyasr_file_new, [], model, lang, 1)
  const words = []
  function drain() {
    for (let p; (p = api.tinyasr_file_next(file));) {
      words.push(...JSON.parse(string(p)))
    }
  }
  for (let i = 0; i < audio.length; i += 80000) {
    const chunk = audio.subarray(i, i + 80000)
    const buffer = put(chunk)
    api.tinyasr_file_push(file, buffer[0], chunk.length)
    release(...buffer)
    drain()
    postMessage({status: 'در حال تبدیل گفتار به متن… ' + Math.floor(100 * (i + chunk.length) / audio.length).toLocaleString('fa-IR') + '٪'})
  }
  api.tinyasr_file_finish(file)
  drain()
  api.tinyasr_file_free(file)
  const text = appendWords('', words).trim()
  if (!text) throw Error('گفتاری تشخیص داده نشد. فایل واضح‌تری انتخاب کنید.')
  return {text, words}
}

async function startSession() {
  const {api, load, put, release, string, model, lang} = await recognizer()
  const session = await load(api.tinyasr_session_new, [], model, lang, api.tinyasr_clock(), 1, 0)
  let committed = '', draft = '', previous = ''
  let words = []
  return chunk => {
    const buffer = chunk && put(chunk)
    const events = chunk ? api.tinyasr_session_push(session, buffer[0], chunk.length)
                         : api.tinyasr_session_finish(session)
    if (buffer) release(...buffer)
    for (const event of JSON.parse(string(events))) {
      if (event.type === 'partial') {
        draft = appendWords(committed, [...event.open, ...event.tail])
      } else if (event.type === 'commit' || event.type === 'replace') {
        if (event.type === 'replace') words = []
        words.push(...event.words)
        committed = appendWords(event.type === 'replace' ? '' : committed, event.words)
        draft = committed
      }
    }
    const text = (chunk ? draft : committed).trim()
    if (!chunk) api.tinyasr_session_free(session)
    if (!chunk || text !== previous) postMessage({text, final: !chunk, words: chunk ? undefined : words})
    previous = text
  }
}

function appendWords(text, words) {
  for (const word of words) {
    if (text && !word.join) text += ' '
    text += word.text
  }
  return text
}

async function translator() {
  const {api, load, put, release, string} = await runtime('tinytranslate')
  const core = await load(api.tinytranslate_core_load, ['core.ttpack'])
  const pair = await load(api.tinytranslate_load,
    ['fa.ttpack', 'fa_in.ttpack', 'en.ttpack', 'en_out.ttpack'], core)
  return text => {
    const input = put(new TextEncoder().encode(text))
    const stream = api.tinytranslate_stream_new(pair, ...input, 1, 4, 0)
    try {
      if (!stream) throw Error('ترجمه شروع نشد')
      let result = ''
      for (let p; (p = api.tinytranslate_stream_next(stream));) result = string(p)
      return result.trim()
    } finally {
      if (stream) api.tinytranslate_stream_free(stream)
      release(...input)
    }
  }
}

let push
onmessage = async ({data}) => {
  try {
    if (data.start) {
      push = await startSession()
      return postMessage({ready: true})
    }
    if (push) return push(data.chunk)
    if (data.audio) return postMessage(await transcribe(data.audio))
    postMessage({status: 'در حال ترجمه به انگلیسی…'})
    const english = (await translator())(data.text)
    if (!english) throw Error('متن فارسی را بررسی کنید و دوباره ترجمه کنید.')
    postMessage({english})
  } catch (error) {
    postMessage({error: error.message})
  }
}
