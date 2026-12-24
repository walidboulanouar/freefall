# Holo Calculator-only grounding check

H Company's [element localization reference](https://hub.hcompany.ai/models-api/element-localization)
specifies integer x/y on 0–1000 and per-axis scaling against the submitted
image. The [Holo4 35B GGUF model card](https://huggingface.co/Hcompany/Holo4-35B-A3B-GGUF)
links that reference. These are conventions, not a claim that a local runtime
loads the model or returns a correct point.

The planner and Live pixel grounder use the same Freefall command-grid
converter. For the exact Holo4 35B GGUF model ID, auto selection now uses
that grid; Holo 3.1 used it already. Explicit config overrides are unchanged.
Scale each axis independently with integer floor and cap the valid endpoint
1000 to the last addressable pixel. Invalid dimensions and coordinates do
not become valid output coordinates. Gemini's separate native 0–999
computer-use adapter is unchanged.

## Proof before scoring

1. From one Apple Calculator window only, retain the exact screenshot bytes,
   decoded width and height, and the matching crop-pixel AX rectangle for a
   known button such as Add. No screen or pointer action is needed to test
   the converter. Freeze the SHA-256 before submitting anything for scoring.
2. Compute a point inside that half-open rectangle independently. Let
   `px=(x0+x1)//2` and `py=(y0+y1)//2` for the measured AX bounds
   `(x0,y0,x1,y1)`. A normalized point that targets those pixels (where
   reachable) is `qx=(1000*px+width-1)//width`,
   `qy=(1000*py+height-1)//height`. For frames over 1000 pixels on an axis,
   grid quantization can skip selected pixel indices; the point must land
   inside the actual button, not necessarily on the exact center pixel.
3. Pass that known x/y JSON through `freefall.holo_geometry.score_normalized_reply`
   with the frozen bytes, SHA-256, same decoded dimensions and bounds.
   Verify it returns a hit. Pass an independently identified off-button
   point and verify it returns a miss. Pass a wrong hash and verify it
   rejects the result. Only then score predictions from that same image.
4. Use the same frozen screenshot and bounds for both model variants.
   Record hit, miss, absent, and invalid separately. Do not convert a
   malformed reply, a new crop, or a moved/resized window into a hit or miss.
   Do not click a model guess.

The synthetic calculator test is only a converter proof: (500,700) on
640×480 maps to (320,336), inside the fixture Add button. It is not an
observed model response or a live macOS Calculator measurement.
