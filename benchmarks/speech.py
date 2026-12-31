import ctypes as c
from array import array
from pathlib import Path
import espeakng_loader as loader

voice = loader.load_library()
rate = voice.espeak_Initialize(2, 0, str(Path(loader.get_data_path()).parent).encode(), 0)
assert rate > 0 and voice.espeak_SetVoiceByName(b'fa') == 0
pcm = array('h')

@c.CFUNCTYPE(c.c_int, c.POINTER(c.c_short), c.c_int, c.c_void_p)
def collect(samples, count, events):
    if count:
        pcm.frombytes(c.string_at(samples, count * 2))
    return 0

voice.espeak_SetSynthCallback(collect)
text = Path('inputs.txt').read_text(encoding='utf8').strip().replace('\n', ' ').encode()
assert voice.espeak_Synth(text, len(text)+1, 0, 1, 0, 1, None, None) == 0
audio = array('f', (pcm[i * rate // 16000] / 32768 for i in range(len(pcm) * 16000 // rate)))
assert len(audio) > 80000 and max(audio) > .05
Path('speech.f32').write_bytes(audio.tobytes())
print(len(audio)/16000)
