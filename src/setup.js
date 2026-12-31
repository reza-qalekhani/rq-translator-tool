const get = id => document.getElementById(id)
const stage = get('stage')
const purpose = {
  'silero_vad.onnx.gz': 'تشخیص بخش‌های گفتاری صدا',
  'tinyasr.wasm': 'اجرای مدل تشخیص گفتار',
  'tinytranslate.wasm': 'اجرای مدل ترجمه',
  'fa.tzf.gz': 'تبدیل گفتار فارسی به متن',
  'core.ttpack.gz': 'هستهٔ مدل ترجمه',
  'fa.ttpack.gz': 'واژگان و بازنمایی متن فارسی',
  'fa_in.ttpack.gz': 'پردازش متن ورودی فارسی',
  'en.ttpack.gz': 'واژگان و بازنمایی متن انگلیسی',
  'en_out.ttpack.gz': 'تولید متن انگلیسی'
}
const messages = {
  consent: 'آیا با دانلود فایل‌های بالا موافقید؟ در صورت قطع اینترنت یا بستن برنامه، دانلود تأییدشده در اجرای بعدی از همان‌جا ادامه می‌یابد.',
  running: 'پس از بررسی فایل‌ها، مترجم در همین صفحه باز می‌شود.',
  verifying: 'در حال بررسی صحت فایل…',
  restart: 'ادامهٔ دانلود فایل اول فهرست ممکن نیست یا فایل معتبر نیست. با تأیید شما فقط همین فایل از ابتدا دانلود می‌شود و دریافت سایر فایل‌ها ادامه می‌یابد.',
  failed: 'دانلود یا بررسی فایل انجام نشد. اتصال اینترنت و امکان ذخیرهٔ فایل را بررسی کنید. بخش‌های دریافت‌شده برای ادامهٔ دانلود حفظ می‌شوند.',
  cancelled: 'دانلود متوقف شد. فایل‌ها روی دستگاه باقی می‌مانند و ادامهٔ دانلود به تأیید شما نیاز دارد.',
  invalid: 'فایل بالا معتبر نیست. آن را از پوشهٔ models خارج کنید و برنامه را دوباره اجرا کنید.',
  ready: 'آماده است. در حال باز کردن مترجم…'
}
const number = n => n.toLocaleString('fa-IR')
const size = n => (n / 1048576).toFixed(2) + ' MiB'
const desktop = window.__TAURI__?.core
let previous
if (desktop) {
  poll()
} else {
  const session = new EventSource('/session')
  window.addEventListener('pagehide', () => session.close())
  session.onerror = () => {
    previous = null
    stage.textContent = 'ارتباط با برنامه قطع شد. اگر اتصال برقرار نشد، Start.vbs را دوباره اجرا کنید.'
    get('choice').hidden = get('cancel').hidden = true
  }
  session.onmessage = event => {
    const data = JSON.parse(event.data)
    if (data.state === 'ready') {
      session.close()
      location.reload()
    } else render(data)
  }
}

async function poll() {
  try {
    const data = await desktop.invoke('model_setup', {route: '/session'})
    if (data.state === 'ready') return location.replace('index.html')
    render(data)
    setTimeout(poll, 250)
  } catch {
    stage.textContent = 'بررسی مدل‌ها انجام نشد. برنامه را ببندید و دوباره اجرا کنید.'
    get('choice').hidden = get('cancel').hidden = true
  }
}

function render({state, file, index, count, completed, received, total, items}) {
  const waiting = ['consent', 'failed', 'cancelled', 'restart'].includes(state)
  if (previous !== state) {
    previous = state
    stage.textContent = messages[state]
    get('plan').hidden = get('choice').hidden = !waiting
    get('live').hidden = waiting
    get('cancel').hidden = waiting || state === 'invalid'
    get('later').hidden = false
    if (waiting) {
      const remaining = items.slice(index)
      const saved = (state === 'restart' ? 0 : received) + remaining.slice(1).reduce((sum, item) => sum + item.saved, 0)
      get('items').replaceChildren()
      for (const item of remaining) {
        const row = get('items').insertRow()
        for (const value of [item.name, size(item.bytes), purpose[item.name]]) row.insertCell().textContent = value
      }
      get('summary').textContent = 'حجم کل فایل‌ها ' + size(total - completed) +
        (saved ? ' · دریافت‌شده ' + size(saved) + ' · باقی‌مانده ' + size(total - completed - saved) : '')
      get('approve').textContent = saved || state !== 'consent' ? 'تأیید و ادامهٔ دانلود' : 'موافقم، دانلود شود'
      if (state === 'restart') get('approve').textContent = 'تأیید و دریافت مجدد فایل'
    }
  }
  if (waiting) return
  get('filename').textContent = file
  get('purpose').textContent = purpose[file]
  const bar = get('progress')
  bar.hidden = !total
  if (total) {
    const done = completed + received
    bar.max = total
    bar.value = done
    get('count').textContent = 'فایل ' + number(index + 1) + ' از ' + number(count)
    get('amount').textContent = size(done) + ' / ' + size(total)
    get('percent').textContent = number(Math.floor(100 * done / total)) + '٪'
  }
}

async function send(route) {
  try {
    if (desktop) {
      await desktop.invoke('model_setup', {route})
      return
    }
    const result = await fetch(route, {method: 'POST'})
    if (!result.ok) throw Error()
  } catch {
    stage.textContent = 'درخواست انجام نشد. دوباره تلاش کنید.'
  }
}
get('approve').onclick = () => send(previous === 'restart' ? '/restart' : '/approve')
get('cancel').onclick = () => send('/cancel')
get('later').onclick = () => {
  if (previous === 'failed') return send('/cancel')
  get('later').hidden = true
  stage.textContent = 'دانلود شروع نشد. می‌توانید این صفحه را ببندید یا هر زمان آماده بودید، دانلود را تأیید کنید.'
}
