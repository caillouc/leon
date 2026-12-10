Tidy what is known in the Project workspace {name}, in this folder, on {today}.

This folder keeps what is known about the projects it lists, its members, not their code. The members, with their folder on this machine:

{members}

What agents noted is kept as it came: one file per lesson in `lessons/`, facts as dated lines under `## Learned` in each profile in `projects/`, lessons about a skill under `## Learned` in that skill in `.agents/skills/`. Make it short and true again:

1. Merge the lessons that say the same thing into one file, and keep its sources.
2. Fold each profile's `## Learned` lines into the profile's own sections and summary, then remove them from `## Learned`. Do the same for each skill's `## Learned` lines, into its steps.
3. Retire what is stale: a lesson, decision or feature note that the members' code or a later note contradicts. Set its header's `status: retired` and say why in one line under its detail; do not delete it.
4. Check a claim against the member's folder when it is on this machine; write "unknown" in place of a guess.

Change nothing in the members' folders. In your last message, list what you merged, folded and retired, and what you could not check, so the user can review it in Changes.
