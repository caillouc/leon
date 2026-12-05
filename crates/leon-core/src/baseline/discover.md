Discover the projects of the Project workspace {name}, from this folder.

This folder keeps what is known about the projects it lists, its members, not their code. The members to discover, with their folder on this machine:

{members}

1. Start one agent per member above with `start_agent`, its `working_directory` the member's folder, ten at a time: start the next one each time one answers. Give each the task below, with its member's name in place of <member>.
2. Once every member has answered, compare the answers with each other and with the profiles already in `projects/`: when one says it uses another, does the other say so too? Are two members called by the same word?
3. Write each member's profile from its answer, and a lesson for each word that misleads: a word two members share, or one that says something else than the member does.
4. In your last message, list what the members disagree on as questions for the user.

The task:

```text
Write the profile of <member>, the project in your working directory: a profile, not an audit. Change no file.

Read first what the project already says: its README, its AGENTS.md or CLAUDE.md, its manifests, its interface descriptions (OpenAPI, protobuf, GraphQL, AsyncAPI), its compose or deployment files, its service catalog file, its own decision records.

Answer in this shape, with a path for each claim, and "unknown" in place of a guess:

{shape}
```

{keep}
