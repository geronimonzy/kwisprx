#!/usr/bin/env python3
"""Makes the live GigaAM-v4 model of this app from the official weights.

    export-gigaam.py OUTPUT_DIR [--keep-fp32 DIR]

The weights and the ONNX export are those of https://github.com/salute-developers/GigaAM (MIT);
its package has to be installed, with torch and torchaudio 2.9 (newer ones have no
`torch.jit.trace`). OUTPUT_DIR gets the four graphs of the streaming RNNT with the e2e head,
the main one quantized to int8 for the processor, and `gigaam-mobile.bin`, which describes them
to `speech-core`. Beside it goes OUTPUT_DIR.zip, the file to publish: stored without compression,
because the app takes the parts out of it by byte ranges. Its `parts` for `catalog.json` are printed.
"""
import argparse
import hashlib
import json
import shutil
import struct
import tempfile
import zipfile
from pathlib import Path

import gigaam
import onnx
from onnxruntime.quantization import QuantType, quantize_dynamic

CONTEXT_MS = 160
HEAD = "e2e"


def names(path):
    return [node.name for node in onnx.load(path, load_external_data=False).graph.input]


def ours(file):
    """The names the app knows the graphs by."""
    return file.removeprefix("v4_")


def describe(model, manifest, source, files, target):
    """`gigaam-mobile.bin`: big-endian, read by speech-core/src/gigaam/metadata.rs."""
    out = bytearray(struct.pack(">ii", 0x47494734, 1))

    def number(value):
        out.extend(struct.pack(">i", value))

    def string(value):
        data = value.encode()
        number(len(data))
        out.extend(data)

    def floats(tensor):
        values = tensor.flatten().tolist()
        number(len(values))
        out.extend(struct.pack(f">{len(values)}f", *values))

    mel = model.preprocessor.featurizer[0]
    floats(mel.spectrogram.window)
    floats(mel.mel_scale.fb)  # bins by mels
    pieces = model.decodings[HEAD].tokenizer.model
    number(pieces.get_piece_size())
    for i in range(pieces.get_piece_size()):
        string(pieces.id_to_piece(i))
        # The engine's own numbers: 0 is text, 1 is never shown, 2 is unknown, 3 is a byte.
        number(
            2 if pieces.is_unknown(i) else 1 if pieces.is_control(i)
            else 3 if pieces.is_byte(i) else 0
        )
    states = [manifest["frontend"]["states"], manifest["states"], None, None]
    for file, shapes in zip(files, states):
        string(ours(file))
        inputs = names(source / file)
        number(len(inputs))
        for name in inputs:
            string(name)
        if shapes is not None:
            number(len(shapes))
            for state in shapes:
                number(len(state["shape"]))
                for size in state["shape"]:
                    number(size)
    target.write_bytes(out)


def pack(folder):
    """The zip of the folder and what `catalog.json` says of its parts."""
    parts = []
    with zipfile.ZipFile(f"{folder}.zip", "w", zipfile.ZIP_STORED) as archive:
        for path in sorted(folder.iterdir()):
            data = path.read_bytes()
            entry = zipfile.ZipInfo(path.name)  # with a fixed date, so that a repeat is identical
            archive.writestr(entry, data)
            parts.append({
                "name": path.name,
                "offset": entry.header_offset,
                "stored": len(data),
                "size": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
                "deflate": False,
            })
    return parts


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("output", type=Path)
    parser.add_argument("--keep-fp32", type=Path)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temporary:
        source = options.keep_fp32 or Path(temporary)
        stream = gigaam.load_model(
            "v4_rnnt", device="cpu", streaming=True, future_context_ms=CONTEXT_MS
        )
        model = stream.model
        if not (source / "streaming.json").exists():
            stream.to_onnx(str(source))
        manifest = json.loads((source / "streaming.json").read_text())
        prefix = manifest["model_name"]
        step = manifest["step"]["file"]
        files = [
            manifest["frontend"]["file"],
            step,
            f"{prefix}_{HEAD}_decoder.onnx",
            f"{prefix}_{HEAD}_joint.onnx",
        ]
        for file in files:
            if file != step:
                shutil.copyfile(source / file, options.output / ours(file))
        quantize_dynamic(
            source / step,
            options.output / ours(step),
            op_types_to_quantize=["MatMul"],
            per_channel=True,
            weight_type=QuantType.QInt8,
        )
        describe(model, manifest, source, files, options.output / "gigaam-mobile.bin")
    print(json.dumps(pack(options.output), indent=2))


if __name__ == "__main__":
    main()
