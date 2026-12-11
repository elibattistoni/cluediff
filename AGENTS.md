# Agent notes for ClueDiff

## The online demo

cluediff.com/demo/ is rebuilt and redeployed from `main` with every merge that changes the app
(see docs/site.md).

- Before opening a pull request for a feature, check whether the demo needs new fake data
  (`src/backend/demo.ts`) to show it. Tell Elisa whether the PR updates the demo, and add the
  data in the same PR.
- Before a PR that changes the app is merged, tell Elisa that the merge redeploys the public
  demo.

## The installed app

After a PR that changes the app is merged, ask Elisa whether to update the installed ClueDiff. After a yes, run `scripts/update-app`.
