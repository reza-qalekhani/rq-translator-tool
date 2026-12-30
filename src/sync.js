const words = get('words')
let cues = [], original = [], current, frame

function syncPlayback() {
  const time = player.currentTime
  let low = 0, high = cues.length
  while (low < high) {
    const mid = (low + high) >>> 1
    if (cues[mid].start <= time + 0.001) low = mid + 1
    else high = mid
  }
  const cue = cues[low - 1]
  const active = cue && !player.ended && time < cue.end + 0.35 ? cue.node : null
  if (current !== active) {
    current?.classList.remove('current')
    active?.classList.add('current')
    current = active
  }
}
function followAudio() {
  syncPlayback()
  if (!player.paused) frame = requestAnimationFrame(followAudio)
}
player.onplay = () => {
  cancelAnimationFrame(frame)
  followAudio()
}
player.onseeking = player.onseeked = player.onpause = player.onended = syncPlayback

// Mirror the textarea behind its text so highlighting never moves the caret.
function renderCues() {
  const text = fa.value
  const fragment = document.createDocumentFragment()
  let offset = 0
  for (const cue of cues) {
    fragment.append(text.slice(offset, cue.index))
    cue.node = document.createElement('span')
    cue.node.textContent = cue.text
    fragment.append(cue.node)
    offset = cue.index + cue.text.length
  }
  words.replaceChildren(fragment)
  syncPlayback()
}
function setCues(tokens) {
  const transcript = fa.value
  cues = []
  let offset = 0
  for (const token of tokens) {
    const text = token.text.trim()
    if (!text) continue
    const index = transcript.indexOf(text, offset)
    if (index < 0) continue
    offset = index + text.length
    const last = cues.at(-1)
    if (last && last.index + last.text.length === index) {
      last.text += text
      last.end = token.end
    } else cues.push({index, text, start: token.start, end: token.end})
  }
  original = cues.map(cue => ({...cue}))
  renderCues()
}
function editCues() {
  if (!original.length) return
  const next = Array.from(fa.value.matchAll(/\S+/gu), m => ({text: m[0], index: m.index}))
  if (!cues.length || (next.length === original.length && next.every((c, i) => c.text === original[i].text))) {
    cues = original
  }
  // Keep unchanged words on either side of the edit anchored to the audio.
  let left = 0, oldRight = cues.length, right = next.length
  function retain(i, j) {
    next[i].start = cues[j].start
    next[i].end = cues[j].end
  }
  while (left < Math.min(right, oldRight) && next[left].text === cues[left].text) {
    retain(left, left)
    left++
  }
  while (right > left && oldRight > left && next[right - 1].text === cues[oldRight - 1].text) {
    retain(--right, --oldRight)
  }
  const start = left < oldRight ? cues[left].start : (cues[left - 1]?.end ?? 0)
  const end = left < oldRight ? cues[oldRight - 1].end : (cues[left]?.start ?? player.duration)
  const step = (end - start) / (right - left || 1)
  for (let i = left; i < right; i++) {
    next[i].start = start + step * (i - left)
    next[i].end = start + step * (i - left + 1)
  }
  cues = next
  renderCues()
}
fa.onclick = event => {
  if (fa.selectionStart !== fa.selectionEnd) return
  const offset = fa.selectionStart
  const cue = cues.find(c => offset >= c.index && offset <= c.index + c.text.length)
  if (!cue) return
  const hit = Array.from(cue.node.getClientRects()).some(r =>
    event.clientX >= r.left && event.clientX <= r.right && event.clientY >= r.top && event.clientY <= r.bottom)
  if (hit) player.currentTime = cue.start
}
