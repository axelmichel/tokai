# Token speed

How Tokai measures how fast your models write (#101), why it measures it
this way, and how to use it.

## Why speed belongs in Tokai

Tokai is built for **tokenmaxxing**: getting the most work out of every token
and every limit you pay for. The limits tell you how much you have left. Speed
tells you what you get for it, and when that changes:

- **Which model gives you output fastest**, on your own work rather than a
  benchmark. The Models view ranks your models side by side over any range.
- **When a session slows down.** A session whose replies drop from 60 to
  20 tok/s while its context climbs past 400k is re-reading more than it
  writes. That is the moment to start a fresh session (Checkup's *Large
  context* flag says the same from the other side).
- **How hard a session is burning right now**, in tokens per minute, next to
  the share of your limit it is using.

Speed is read from the tools' own logs, like every other Tokai figure. Tokai
never calls a model to measure it.

## What the number means

```text
tok/s = output tokens of a turn ÷ (end of the reply − the prompt or tool result before it)
```

A **turn** is one model reply: it starts when the prompt or the tool result
the model answers is written, and ends at the model's last output of that
reply. A tool's own run time is never inside a turn.

The figure is **end to end**: it includes the wait for the first token and any
queueing at the provider, so it is lower than a model's raw decoding speed.
That is deliberate: it is the speed you actually get. The UI says so in every
tooltip.

## The flow

One turn finder (`src-tauri/src/providers/history/speed.rs`) feeds both views.

```mermaid
flowchart LR
  subgraph Logs["The tools' own logs (read-only)"]
    C["Claude Code<br/>projects/**/*.jsonl"]
    X["Codex<br/>sessions/**/rollout-*.jsonl"]
    O["OpenCode<br/>opencode.db → message, session_message"]
  end
  C --> F
  X --> F
  O --> F
  F["Turn finder<br/>speed.rs<br/>turn = (end, output, ms)"]
  F -- "tail read on every Live refresh<br/>sessions.rs, session_codex.rs" --> S["ActiveSession<br/>lastTurnTokS, recentTokS,<br/>burnPerMin"]
  F -- "appended lines only,<br/>from each file's offset" --> B["HourBucket per model<br/>+ timedOutput, timedMs"]
  S --> L["Live: 206K · 48 t/s"]
  B --> M["Models: Avg tok/s<br/>Σ output ÷ Σ seconds"]
```

- **Live** gets four fields on the session rows it already builds from a
  bounded tail read of each recent log. No extra file is opened.
- **Models** gets two counters on the 15-minute history buckets it already
  sums: timed output tokens and timed milliseconds. Because they live in the
  buckets, the average follows whatever range you pick. Buckets saved before
  this change carry zero, so no log is read again: the column fills in as new
  turns arrive and shows a dash until then.

## Where a turn starts and ends

Each tool writes its log differently, so each has its own boundaries.

```mermaid
sequenceDiagram
  autonumber
  participant U as Prompt / tool result
  participant M as Model output
  participant T as Tool
  participant L as Log line written
  Note over U,L: Claude Code
  U->>L: user line (turn starts)
  M->>L: thinking (reply id A)
  M->>L: text (reply id A)
  M->>L: tool_use (reply id A): turn ends here
  T->>L: tool_result (starts the next turn)
  Note over U,L: Codex
  U->>L: user_message or *_call_output (turn starts)
  M->>L: reasoning
  M->>L: function_call: turn ends here
  T->>L: function_call_output (starts the next turn)
  L->>L: token_count (closes the turn, never times it)
```

- **Claude Code**: from a `user` line (a prompt or a tool result) to the last
  line of the reply. A reply is written one line per content block, all with
  the same message id and the same usage, so its tokens are counted once and
  its end moves with each line.
- **Codex**: from `user_message` or a tool's output to the model's last item
  (reasoning, message, tool call). Codex writes the turn's `token_count` after
  the tool has run, in one measured case 990 seconds later. Timing to it would
  put the tool's run time into the turn and make the median look like about
  1,000 tok/s, so `token_count` only closes the turn.
- **OpenCode**: one message row holds `time.created` and `time.completed`.
  OpenCode 2 also notes `time.streamed`, when the model stopped writing; its
  turn ends there, before its tools finish.
- **Cursor, Antigravity, pi**: their records do not say when a reply started
  and ended, so they show a dash, never an estimate.

## The reader: one small state machine

Claude Code and Codex logs are streams, read a piece at a time, so each reader
walks them line by line through three states. The state is saved in the
file's cursor, so a reply split across two reads still gets its full length on
the next one.

```mermaid
stateDiagram-v2
  [*] --> Waiting
  Waiting --> Prompted: prompt or tool result (start = its time)
  Prompted --> Prompted: another prompt or tool result (start moves)
  Prompted --> Replying: first model output (end = its time)
  Replying --> Replying: more output of the same reply (end moves)
  Replying --> Prompted: turn closes → (end, output, end − start)
```

The turn closes on:

- **Claude Code**: the next reply (a new message id) or a new prompt. A tool
  result does *not* close it, because Claude Code can run a tool while the
  reply is still streaming and then write more of the same reply.
- **Codex**: the `token_count` that follows. A tool output that arrives before
  it is held as the start of the next turn.

A reply with no prompt or tool result before it in the part read (a tail read
that starts mid-reply) is not timed.

## Rules that keep the figures honest

| Rule | Why |
| --- | --- |
| Turns under **20 output tokens** or of at most **0.1 s** are left out of every speed. | Tool acknowledgements and clock ties say nothing about the model and would spike the numbers. Their tokens still count everywhere else. |
| Averages are **Σ output ÷ Σ time**, never a mean of rates. | A 25-token reply in 0.2 s (125 tok/s) and a 1,500-token reply in 30 s (50 tok/s) average to 87.5 as rates, but the model delivered 50.5. |
| Timestamps are read **to the millisecond**. | Most turns take a few seconds; whole seconds would be off by up to 50%. |
| **Codex output is not doubled.** | Its `output_tokens` already include reasoning. OpenCode reports reasoning separately, so there it is added. |
| A reply copied into a resumed Claude session is **timed once**, like its tokens. | Resumed sessions copy earlier replies into the new file. |
| Live's speed **fades after 2 minutes** with no new turn. | An old figure should never be read as live output. |

## What you see

**Analytics → Live**, Active agents: the Context column becomes **Context ·
speed**, such as `206K · 48 t/s`. Hover it for:

- **Last turn**: speed, output tokens and time of the newest timed turn.
- **Recent average**: Σ output ÷ Σ time over the timed turns in the part of
  the log read (the last 4 MB), so "recent", not the whole session.
- **Last 5 minutes**: fresh tokens (input, output, cache writes) per minute,
  a Claude Code session's subagents included.

**Analytics → Models**: an **Avg tok/s** column, all timed output over all
timed time for each model in the range. Hover it for the totals behind it.

## Reading the numbers

- Compare models on **your** work: the same model can be fast on short edits
  and slow on long reasoning. Use a range with enough turns (7D or 30D).
- A **drop within one session** usually means a growing context or longer
  reasoning, not a slower provider. Check the context beside it.
- A **drop across every session at once** is the provider: queueing and
  load show up in end-to-end speed first.
- Speed and burn are separate: a fast model with a large context can burn a
  limit faster than a slow one.

## Subagents

The **last 5 minutes** figure and the burn share beside it include a Claude
Code session's subagents (#136): their logs sit under the session's and they
get no row of their own. Codex and OpenCode subagents have their own rows and
count there.

Speed itself is always the session's own. Tokai shows no tok/s per subagent:
most have finished before anyone could act on it.
