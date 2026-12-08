---
title: AI Agent Settings - ZZZ
description: "Customize ZZZ's AI agent: model selection through your agent, tool approval, auto-run commands, notifications, and panel options."
---

# Agent Settings

Settings for ZZZ's Agent Panel, including UI preferences and tool permissions.

## Model Settings {#model-settings}

Models are provided by the external agent you connect over the Agent Client
Protocol. Select the model from the [Agent Panel](./agent-panel.md) model
selector; ZZZ does not store model choices for a native provider. See
[Models](./models.md) and [External Agents](./external-agents.md).

## Agent Panel Settings {#agent-panel-settings}

Note that some of these settings are also surfaced in the Agent Panel's settings UI, which you can access either via the `agent: open settings` action or by the dropdown menu on the top-right corner of the panel.

### Font Size

Use the `agent_ui_font_size` setting to change the font size of rendered agent responses in the panel.

```json [settings]
{
  "agent_ui_font_size": 18
}
```

> Editors in the Agent Panel—such as the main message textarea—use monospace fonts and are controlled by `agent_buffer_font_size` (which defaults to `buffer_font_size` when unset).

### Default Tool Permissions

> **Note:** In ZZZ v0.224.0 and above, tool approval uses the `agent.tool_permissions` settings described below.

The `agent.tool_permissions.default` setting controls the baseline tool approval behavior for ZZZ's native agent:

- `"confirm"` (default) — Prompts for approval before running any tool action
- `"allow"` — Auto-approves tool actions without prompting
- `"deny"` — Blocks all tool actions

```json [settings]
{
  "agent": {
    "tool_permissions": {
      "default": "confirm"
    }
  }
}
```

Even with `"default": "allow"`, per-tool `always_deny` and `always_confirm` patterns are still respected, so you can auto-approve most actions while keeping guardrails on dangerous or sensitive ones.

### Per-tool Permission Rules {#per-tool-permission-rules}

For granular control over individual tool actions, use the `tools` key inside `tool_permissions` to configure regex-based rules that auto-approve, auto-deny, or always require confirmation for specific inputs.

Each tool entry supports the following keys:

- `default` — Fallback when no patterns match: `"confirm"`, `"allow"`, or `"deny"`
- `always_allow` — Array of patterns that auto-approve matching actions
- `always_deny` — Array of patterns that block matching actions immediately
- `always_confirm` — Array of patterns that always prompt for confirmation

```json [settings]
{
  "agent": {
    "tool_permissions": {
      "default": "allow",
      "tools": {
        "terminal": {
          "default": "confirm",
          "always_allow": [
            { "pattern": "^cargo\\s+(build|test|check)" },
            { "pattern": "^git\\s+(status|log|diff)" }
          ],
          "always_deny": [{ "pattern": "rm\\s+-rf\\s+(/|~)" }],
          "always_confirm": [{ "pattern": "sudo\\s" }]
        },
        "edit_file": {
          "always_deny": [
            { "pattern": "\\.env" },
            { "pattern": "\\.(pem|key)$" }
          ]
        }
      }
    }
  }
}
```

#### Pattern Precedence

When evaluating a tool action, rules are checked in the following order (highest priority first):

1. **Built-in security rules** — Hardcoded protections (e.g., `rm -rf /`) that cannot be overridden
2. **`always_deny`** — Blocks matching actions immediately
3. **`always_confirm`** — Requires confirmation for matching actions
4. **`always_allow`** — Auto-approves matching actions. For the terminal tool with chained commands (e.g., `echo hello && rm file`), **all** sub-commands must match an `always_allow` pattern
5. **Tool-specific `default`** — Per-tool fallback when no patterns match (e.g., `tools.terminal.default`)
6. **Global `default`** — Falls back to `tool_permissions.default`

#### Case Sensitivity

Patterns are **case-insensitive** by default. To make a pattern case-sensitive, set `case_sensitive` to `true`:

```json [settings]
{
  "agent": {
    "tool_permissions": {
      "tools": {
        "edit_file": {
          "always_deny": [
            {
              "pattern": "^Makefile$",
              "case_sensitive": true
            }
          ]
        }
      }
    }
  }
}
```

#### `copy_path` and `move_path` Patterns

For the `copy_path` and `move_path` tools, patterns are matched independently against both the source and destination paths. A `deny` or `confirm` match on **either** path takes effect. For `always_allow`, **both** paths must match for auto-approval.

#### MCP Tool Permissions

MCP tools use the key format `mcp:<server_name>:<tool_name>` in the `tools` configuration. For example:

```json [settings]
{
  "agent": {
    "tool_permissions": {
      "tools": {
        "mcp:github:create_issue": {
          "default": "confirm"
        },
        "mcp:github:create_pull_request": {
          "default": "deny"
        }
      }
    }
  }
}
```

The `default` key on each MCP tool entry is the primary mechanism for controlling MCP tool permissions. Pattern-based rules (`always_allow`, `always_deny`, `always_confirm`) match against an empty string for MCP tools, so most patterns won't match — use the tool-level `default` instead.

See the [Tool Permissions](./tool-permissions.md) documentation for more examples and complete details.

> **Note:** Before ZZZ v0.224.0, tool approval was controlled by the `agent.always_allow_tool_actions` boolean (default `false`). Set it to `true` to auto-approve tool actions, or leave it `false` to require confirmation for edits and tool calls.

### Edit Display Mode

Control whether to display review actions (accept & reject) in single buffers after the agent is done performing edits.
The default value is `false`.

```json [settings]
{
  "agent": {
    "single_file_review": false
  }
}
```

### Sound Notification

Control whether to hear a notification sound when the agent is done generating changes or needs your input. The default value is `never`.

- `"never"` (default) — Never play the sound.
- `"when_hidden"` — Only play the sound when the agent panel is not visible.
- `"always"` — Always play the sound on completion.

```json [settings]
{
  "agent": {
    "play_sound_when_agent_done": "never"
  }
}
```

### Message Editor Size

Use the `message_editor_min_lines` setting to control the minimum number of lines of height the agent message editor should have.
It is set to `4` by default, and the max number of lines is always double of the minimum.

```json [settings]
{
  "agent": {
    "message_editor_min_lines": 4
  }
}
```

### Modifier to Send

Require a modifier (`cmd` on macOS, `ctrl` on Linux) to send messages. Prevents accidental sends while editing.
The default value is `false`.

```json [settings]
{
  "agent": {
    "use_modifier_to_send": true
  }
}
```

### Edit Card

Use the `edit_card_display` setting to control how edit cards behave in the Agent Panel.
It is set to `always_expanded` by default, which shows the full diff.
Setting it to `auto` folds a finished edit away, and `always_collapsed` keeps a card folded until it is clicked.

```json [settings]
{
  "agent": {
    "edit_card_display": "auto"
  }
}
```

### Tool Call Card

Use the `tool_call_display` setting to control how tool calls other than edits, such as a shell command, behave in the Agent Panel.
It is set to `auto` by default, which keeps a card open while the call runs and folds it away when it finishes successfully.
A call that fails stays open so the failure is visible.
Setting it to `always_expanded` keeps the output on screen, and `always_collapsed` keeps a card folded until it is clicked.

```json [settings]
{
  "agent": {
    "tool_call_display": "always_expanded"
  }
}
```
