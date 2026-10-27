# Triage Labels

The skills speak in terms of five canonical triage roles. This file maps them to label names in It's a Plan project `jm.CRT`. Resolve their IDs through the [project tracker setup](issue-tracker.md); labels are separate from workflow columns.

| Label in mattpocock/skills | Label in our tracker | Meaning                                  |
| -------------------------- | -------------------- | ---------------------------------------- |
| `needs-triage`             | `needs-triage`       | Maintainer needs to evaluate this issue  |
| `needs-info`               | `needs-info`         | Waiting on reporter for more information |
| `ready-for-agent`          | `ready-for-agent`    | Fully specified, ready for an AFK agent  |
| `ready-for-human`          | `ready-for-human`    | Requires human implementation            |
| `wontfix`                  | `wontfix`            | Will not be actioned                     |

When a skill mentions a role (e.g. "apply the AFK-ready triage label"), use the corresponding label string from this table.

Preserve unrelated labels when changing the triage role: `labelIds` replaces the complete set. `/triage` also uses category labels `bug` and `enhancement`; `/wayfinder` uses `wayfinder:map` and `wayfinder:<type>`. Create labels by exact name when needed and permitted, without substituting issue types or columns for labels.

## Provisioning status

On 2026-09-29, the live project had no labels and the configured agent had no label creation permission. The 20 migrated issues preserve `ready-for-agent` in their provenance text; applying the native label remains pending. This is a configuration vocabulary, not proof that labels exist on the server. Recheck the project on each operation. If a required label is missing and creation is denied, report that specific pending step and request its creation or the relevant permission.
