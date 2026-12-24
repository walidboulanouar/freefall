# The fast pointer

Off by default. It does the mouse part of a step, `point "Click the Save button"`, without waiting for the planner model to look at the whole screen.

## How it works

1. **Control book.** A reviewed file of small pictures of known controls. Code finds the picture on the screen. It clicks only if exactly one place matches.
2. **Small local model.** It sees the screen at 768 px, then an enlarged crop around its own answer. The two answers must land on the same spot.
3. **Large local model.** The same two looks.
4. **Not sure.** It says so and clicks nothing.

It returns lines to the brain. The safety gate, confirmations, window checks and stop key work as before. A click is never sent twice. "Done" needs a visible change on the screen; no change is reported as no change.

```toml
pointer = "fast"
fast_book = "/path/to/book.json"
fast_small = "ollama:qwen3-vl:4b-instruct"
fast_large = "ollama:qwen3-vl:8b-instruct"
```

Models must be on this computer. A config file in the working directory cannot set these fields. A book must state that it is synthetic and patient-free, and cannot hold a whole screen.

## Where the time goes today

From the timing lines of 35 real Holo4 35B picture requests on an M4 Max (no prompts or pictures were read):

| Stage | Median | p95 |
|---|---|---|
| Reading the picture and prompt (prefill) | 6.1 s | 15.4 s |
| Writing the answer (decode) | 0.9 s | 8.1 s |

The last turns before this work took 4.2 to 5.3 s, of which prefill was 80 to 90%. Offscreen capture took about 40 ms and shrinking plus JPEG about 13 ms. Live Mac capture was not measured. Another training job shared the GPU, so these are not idle-machine numbers.

Ollama also unloads the model after 5 idle minutes by default. Reloading took 2 to 9 s warm and about 30 s cold. A longer `keep_alive` should avoid that. It is not changed here and not tested.

## Results

Everything here is synthetic: six invented office apps drawn in an offscreen browser at 1440 x 900 points, 2x (2880 x 1800 pixels). No real screen, app or patient was involved. Raw rows: `training/fastpath/results/2026-12-23.json`.

### Finding the control: book alone, 729 cases

| Screen | Right | Wrong target | Time, median / p95 |
|---|---|---|---|
| Same, new data, moved, resized, look-alike added | 365 of 365 | 0 | about 0.12 / 0.19 s |
| Control missing or greyed out | 146 of 146 refused | 0 | 0.13 / 0.19 s |
| Dark mode or 112% zoom | 0 of 146, all refused | 0 | under 0.14 s |
| Two apps not in the book | 0 of 36, all refused | 0 | under 0.13 s |

The matching limits were tuned on seeds 100 and up. The coarse search was then changed after seeing misses on these test seeds, so treat the 365 of 365 as a fitted result, not a blind one.

### Finding the control: models, same 24 cases each

18 clickable, 6 missing or greyed out.

| Model and picture | Right | Wrong target | Correct refusals | Median |
|---|---|---|---|---|
| Holo4 35B, 1280 px, one look | 18 of 18 | 4 | 0 of 6 | 2.8 s |
| Holo4 35B, two looks | 17 of 18 | 2 | 2 of 6 | 4.1 s |
| Qwen3-VL 8B, 1280 px, one look | 17 of 18 | 0 | 4 of 6 | 3.9 s |
| Qwen3-VL 4B, 768 px, one look | 12 of 18 | 2 | 3 of 6 | 1.0 s |
| Qwen3-VL 4B, 768 px, two looks | 13 of 18 | 0 | 5 of 6 | 2.1 s |

Holo4 found every visible control. When the control was not there it usually picked something else. That is the main risk in clicking on its answer alone. 24 cases is a small sample.

### Whole steps: find, gate, click, check

The real brain, safety gate, executor and frame buffer, with the Mac app's change detection copied in the test camera. The planner was scripted, so planner time is **not** included.

| Setup | Clickable steps done | Wrong target | Repeat clicks | Median / p95 of successful steps |
|---|---|---|---|---|
| Book, known and unknown apps | 22 of 36 | 0 | 0 | 0.33 / 0.35 s |
| Book, three runs at once | 64 of 108 | 0 | 0 | 0.52 / 1.08 s |
| Holo4 only, 768 then crop | 7 of 12 | 0 | 0 | 2.7 / 2.7 s |
| Book, then 4B, then 8B | 12 of 12 | 0 | 0 | 0.45 / 17.2 s |

- The 17 s step is one fall-through to the 8B model on a busy GPU. The p95 with models is not good enough yet.
- In the last two rows, one click each landed on a greyed-out button. It did nothing and was reported as no change.
- The safety gate held Trash and Transfer for confirmation, as it should. Those count as not done.
- In all 224 steps, "done" matched what the page itself recorded.
- Of a 0.33 s book step: 0.13 s finding, 0.02 s gate and click, 0.19 s waiting to see the change.

### What is not shown

- Real apps, remote desktops such as Citrix, live capture, or drag, scroll and typing.
- Parity with OpenAI Skydive. It cannot be run here. Reports of 0.2 to 1.7 s a step are second-hand and disagree with each other.
- "The screen changed" is not proof that the right thing happened. An unrelated change at the same moment would pass.

## What others do

- **Holo4** ([docs](https://hub.hcompany.ai/models-api/element-localization)): finding a control is its own call, thinking off, temperature 0, 0 to 1000 grid. No full agent harness was found published. In its [public runs](https://huggingface.co/datasets/Hcompany/trajectories) (Apache 2.0), the 35B model took a median of 4.9 s a step on OSWorld and finished 81% of tasks. That is our computation from the index.
- **UI-TARS** ([2501.12326](https://arxiv.org/abs/2501.12326)): one model plans and points; trained on its own mistakes. No latency published.
- **Ferret-UI Lite** ([2509.26539](https://arxiv.org/abs/2509.26539)): 3B, looks, crops, looks again. This is where the second look comes from. Its refusal score is 0.
- **ShowUI** ([2411.17465](https://arxiv.org/abs/2411.17465)): 2B, drops about a third of picture tokens. Training got faster; dropping them at test time cost accuracy.
- **OSWorld-G** ([2505.13227](https://arxiv.org/abs/2505.13227)): scores refusal as its own category, as the tests here do.

## Training plan

1. **Record.** `training/fastpath/record.py` clicks each known control once on an invented screen, saves its picture, and replays it on 5 kinds of changed screen before keeping it. 73 of 73 were kept.
2. **Export.** `training/fastpath/export.py` writes chat rows for a small model. 438 train, 73 validation and 216 unseen-app rows, one third of them refusals. No seed is shared with the tests.
3. **Train.** A LoRA on Qwen3-VL 4B, starting when the GPU is free. Not started.
4. **Accept only if**, on at least 300 unseen-app cases, one look at 768 px gives: no wrong targets, at least 95% right, at least 95% correct refusals, and a p95 under 1.5 s on an idle GPU. Then try it on real, patient-free apps with a person watching.
5. **Never** train on or build a book from a screen with real patient data.

## Run it

```sh
export PLAYWRIGHT=/path/to/node_modules/playwright
python training/fastpath/record.py --out training/fastpath/out
python training/fastpath/bench_locate.py make --out /tmp/locate
python training/fastpath/bench_locate.py book --out /tmp/locate --book training/fastpath/book.json
python training/fastpath/bench_locate.py report --out /tmp/locate
python training/fastpath/bench_loop.py --book training/fastpath/book.json --out /tmp/loop.jsonl --arm book
```
