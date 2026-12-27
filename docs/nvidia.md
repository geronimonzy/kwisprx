# GigaAM-v4 on an NVIDIA card

Linux only, and optional: GigaAM-v4 is fast enough on the processor.

The live GigaAM-v4 moves to a card only when an NVIDIA card is picked by name. “Automatic”
and “Processor” keep it on the processor, and it cannot run on AMD or Intel graphics. The card
is found by UUID, or PCI address, among those the NVIDIA driver lists.

It needs CUDA 13 from the system and an optional component, which the app does not download
yet:

```
~/.local/share/kwispr-live/cuda/     # `cuda/` beside `model_directory`
  lib/    libonnxruntime.so, libonnxruntime_providers_shared.so and _cuda.so
          (ONNX Runtime 1.32.0, gpu_cuda13 build), libcudnn*.so.9 (cuDNN 9)
  model/  the FP32 graphs and gigaam-mobile.bin, named as in the int8 model
```

It runs in a `kwispr-engine` process of its own, since ONNX Runtime can be loaded only once per
process: switching needs no restart, ending the process returns the card's memory, and a driver
crash stays out of the app. When something is missing, CUDA fails to start, or it stops in the
middle of a dictation, the processor takes over (hearing that dictation from its start) and the
window says why. Choosing “Processor” and then the card tries again.

The point is a free processor, not speed. The engine makes CUDA sleep while the card works
(by default it spins on a core). CPU time per minute of speech on a loaded Ryzen 7 7700 with an
RTX 3080 Ti, 130 s of speech at real pace: 12–14 s on the processor (4 threads), 7 s with the
card (16–17 s without the blocking wait). The engine holds about 1.4 GB of the card's memory.

