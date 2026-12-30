registerProcessor('microphone', class extends AudioWorkletProcessor {
  constructor() {
    super()
    this.buffer = new Float32Array(2048)
    this.used = 0
    this.port.onmessage = () => {
      if (this.used) this.port.postMessage(this.buffer.slice(0, this.used))
      this.port.postMessage(null)
      this.done = true
    }
  }
  process(inputs) {
    if (this.done) return false
    const samples = inputs[0][0]
    if (samples) {
      this.buffer.set(samples, this.used)
      this.used += samples.length
      if (this.used === this.buffer.length) {
        this.port.postMessage(this.buffer)
        this.used = 0
      }
    }
    return true
  }
})
