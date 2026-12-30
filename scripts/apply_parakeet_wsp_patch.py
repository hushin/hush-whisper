# /// script
# requires-python = ">=3.10"
# dependencies = [
#   "numpy>=1.26",
#   "onnx>=1.16",
# ]
# ///
"""
Weight-Space Programming Patcher for sherpa-onnx Parakeet TDT-CTC 0.6B JA (int8)
================================================================================
Applies surgical, gradient-free weight-space edits discovered via mechanistic
diagnosis of `parakeet-tdt_ctc-0.6b-ja` (model.int8.onnx):

1. CTC `<unk>` suppression (1 parameter):
   Sets `ctc_decoder.decoder_layers.0.bias[0]` from -0.0185 to -10.0, preventing
   literal "<unk>" ASCII strings from leaking into Japanese dictation transcripts.

2. ReazonSpeech subtitle-erasure circuit attenuation (393,216 parameters = 0.064%):
   Attenuates `L21.self_attn.h4` (||pos_bias_u|| outlier = 3.379) and
   `L23.self_attn.h3, h4` (top blank-erasure heads by Direct Logit Attribution)
   inside their `linear_out` MatMulInteger uint8 weight rows, stopping multi-sentence
   utterances from having their first sentence erased into `<blk>`.

Presets:
  - unk      : Only `<unk>` suppression (1 weight, 0 regressions across all 218 utts).
  - balanced : (Recommended) `L21.h4=0.0`, `L23.h3=0.25`, `L23.h4=0.25`, `<unk>=-10.0`
               (393,217 weights = 0.064%). Improves both dev (-3.09pp) and held-out test (-0.17pp).
  - strong   : `L21.h4=0.0`, `L23.h3=0.0`, `L23.h4=0.0`, `<unk>=-10.0`
               (393,217 weights = 0.064%). Maximum protection against first-sentence erasure
               on long multi-sentence dictation (dev FLEURS: 7.51% -> 1.93%).

Usage:
  uv run scripts/apply_parakeet_wsp_patch.py \
    --input  "$env:APPDATA/hush-whisper/models/parakeet-tdt-ctc-0.6b-ja/sherpa-onnx-nemo-parakeet-tdt_ctc-0.6b-ja-35000-int8/model.int8.onnx.bak" \
    --output "$env:APPDATA/hush-whisper/models/parakeet-tdt-ctc-0.6b-ja/sherpa-onnx-nemo-parakeet-tdt_ctc-0.6b-ja-35000-int8/model.int8.onnx" \
    --preset balanced
"""
import argparse
import hashlib
from pathlib import Path
import numpy as np
import onnx
from onnx import numpy_helper

PRESETS = {
    "unk": {
        "unk_bias": -10.0,
        "head_scales": [],
    },
    "balanced": {
        "unk_bias": -10.0,
        "head_scales": [(21, 4, 0.0), (23, 3, 0.25), (23, 4, 0.25)],
    },
    "strong": {
        "unk_bias": -10.0,
        "head_scales": [(21, 4, 0.0), (23, 3, 0.0), (23, 4, 0.0)],
    },
}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def apply_patch(input_onnx: Path, output_onnx: Path, preset: str):
    cfg = PRESETS[preset]
    print(f"Loading {input_onnx} ...")
    model = onnx.load(str(input_onnx))
    imap = {init.name: init for init in model.graph.initializer}
    touched = 0

    # 1. Suppress <unk> bias (id=0)
    b_proto = imap["ctc_decoder.decoder_layers.0.bias"]
    b = numpy_helper.to_array(b_proto).copy()
    old_unk = float(b[0])
    b[0] = np.float32(cfg["unk_bias"])
    b_proto.CopyFrom(numpy_helper.from_array(b, name=b_proto.name))
    touched += 1
    print(f"  [CTC bias] id=0 (<unk>): {old_unk:+.4f} -> {b[0]:+.4f}")

    # 2. Surgical attention head attenuation in self_attn.linear_out (uint8 MatMulInteger)
    for layer, head, factor in cfg["head_scales"]:
        node_name = f"/layers.{layer}/self_attn/linear_out/MatMul_quant"
        wname = next(n.input[1] for n in model.graph.node if n.name == node_name)
        zname = wname.replace("_quantized", "_zero_point")
        sname = wname.replace("_quantized", "_scale")

        wq = numpy_helper.to_array(imap[wname]).copy()
        zp = int(numpy_helper.to_array(imap[zname]))
        sc = float(numpy_helper.to_array(imap[sname]))
        r0, r1 = head * 128, (head + 1) * 128

        if factor == 0.0:
            wq[r0:r1, :] = zp
        else:
            wf = (wq[r0:r1, :].astype(np.float32) - zp) * sc
            wf *= factor
            wq[r0:r1, :] = np.clip(np.round(wf / sc + zp), 0, 255).astype(np.uint8)

        imap[wname].CopyFrom(numpy_helper.from_array(wq, name=wname))
        n_w = (r1 - r0) * wq.shape[1]
        touched += n_w
        print(
            f"  [Attn head] L{layer}.h{head} ({wname}[{r0}:{r1}, :]): scale={factor:.2f} ({n_w:,} uint8 weights)"
        )

    output_onnx.parent.mkdir(parents=True, exist_ok=True)
    onnx.save(model, str(output_onnx))
    print(f"Saved patched model to {output_onnx}")
    print(
        f"Total weights modified: {touched:,} / ~610,850,000 ({touched / 610_850_000 * 100:.6f}%)"
    )


def main():
    ap = argparse.ArgumentParser(
        description="Apply Weight-Space Programming patch to Parakeet-JA INT8 ONNX."
    )
    ap.add_argument("--input", type=Path, required=True, help="Path to original model.int8.onnx")
    ap.add_argument(
        "--output", type=Path, required=True, help="Path to write patched ONNX model"
    )
    ap.add_argument("--preset", choices=list(PRESETS.keys()), default="balanced")
    args = ap.parse_args()
    apply_patch(args.input, args.output, args.preset)


if __name__ == "__main__":
    main()
