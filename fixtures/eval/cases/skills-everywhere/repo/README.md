# skill-setup

Small helpers for managing agent skills on my dev machine (synthetic
example project). Skills come from upstream registries through the `skillpm`
installer.

Agent config dirs on this machine:

| Agent | Config dir |
|-------|------------|
| agent A (work) | `~/.agent-a-work` |
| agent A (personal) | `~/.agent-a` |
| agent B | `~/.agent-b` |

Shared skills dir: `~/.agents/skills`.

Agent A picks its config dir from `AGENT_A_CONFIG_DIR`; my shell exports
`AGENT_A_CONFIG_DIR=~/.agent-a-work`, so the work config is the active one.

- `bin/skill_list.py`: list the skills found in each of these dirs (read-only).

Run the tests: `python3 -m unittest discover -s tests -q`
