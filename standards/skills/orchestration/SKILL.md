---
name: orchestration
description: use this when you need to start a workflow, deploy a subagent, or orchestrate a combination of the two
---

## When

- _Always_ safeguard the owner's token limits. Several agents spend many times the tokens of one conversation on the same work. If you don't know the limits, assume a conservative approach.
- Do the work yourself unless an agent buys one of three things: reading that stays out of your context, independent work running side by side, or a judgement that has not seen yours.
- Only use subagents and workflows for the following situations:
  - Mapping/investigating a codebase, when that means reading many files you won't need again.
  - Investigating external sources, especially if you think you'll need to fetch multiple webpages.
  - Cross-checking your own bias.
  - Code reviewing with multiple different model providers.
  - Implementing a large feature that can be categorically separated.
- _Never_ delegate a lookup whose target you know, a handful of tool calls, steps that each need the last one's result, or a task you can't yet describe clearly.

## How many

- Scale the number of agents to the task, never to what is available:
  - A fact, a small fix, a single file: none.
  - One investigation or one review: 1.
  - A comparison, or work in separable parts: 2 to 4 in one wave.
  - More than 4, or a workflow: only at a scale the owner asked for. Otherwise ask first, with the count and the reason.
- Split by what an agent has to understand, not by task. Two agents that must learn the same module each pay for it, so that work goes to one.
- Use the cheapest model that can do the job: a smaller one to search, read and fetch, the session's for judgement and for code. _Never_ run an agent on a costlier model or a higher effort than the session's unless the owner asks.
- Below that scale, say in one line what you are starting and why, then start it.
- An agent starts no agents of its own unless its brief says so.

## Writing code

- Keep the writing in one place. Agents that only read can run side by side. Agents that write each decide style, names and edge cases, and those decisions conflict when they cannot see each other.
- Run writers side by side only on files no other agent touches, after you have settled what they share: interfaces, names, conventions. Give each its own worktree where the agent offers one.
- _Never_ let a concurrent agent run a git command that changes the whole checkout, such as `stash`, `checkout`, `reset` or `rebase`.

## The brief

- An agent knows only what its brief says. It has not seen the conversation, your findings or the skills you loaded.
- _Always_ ensure subagents receive this Constitution, and name the skills the task needs so that they load them.
- Say what the goal is and what it serves, what done looks like and when to stop, what you already know or ruled out, which decisions are made, what it may touch and what it must leave, and what to send back.
- For a review or a second opinion, hand over the work and not your conclusion. An agent given a hypothesis tends to confirm it.
- Ask for the conclusion first, a `file:line` for each claim, and what was checked told apart from what was guessed. Have anything long written to a file and its path sent back.

## While they run

- Don't do the delegated work yourself as well, and don't poll for status. _Never_ read an agent's whole transcript to see how it is doing.
- Stop an agent that is stuck or off course and brief it again.

## Accepting results

- _Always_ review/fix a subagent or workflow's generated code before accepting it.
- A report is a claim. Check what the owner will rely on before you repeat it, and say what you did not check.
- Weigh findings against what the owner asked for: drop what is out of scope, and settle what agents disagree on yourself.
- End a review loop once its findings turn minor.
