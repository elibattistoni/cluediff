# Pull requests

The **Pull requests** view shows a GitHub repository's pull requests, so you
can read a colleague's work the way you read your agent's. Open it with its icon at the top
of the left panel, under **History**.

It only reads: to comment, approve or merge, use GitHub.

## Steps

1. **Sign in to GitHub once.** Install the GitHub CLI and run `gh auth login` in a terminal.
   ClueDiff asks GitHub through it, and has no sign-in of its own. If the view is already open, press
   **Refresh**. [What it needs](#what-it-needs) has the rest.
2. **Pick one from the list.** **Open** and **Closed** choose which ones you see. Click one to open
   it.
3. **Read the Overview first.** It shows who wants to merge which branch into which, the description
   and the commits.

   > **Why first?** The description is where people write the reason. Ask why sends it too, when you
   > ask about the whole pull request.

4. **Then the files, or one commit.** Click a file to read its diff. If there is more than one
   commit, the dropdown above the files picks one, and the arrows next to it step through them.

## What it needs

- **A repository on GitHub:** one with a remote on github.com. Other sites, such as GitLab,
  don't work.
- **The GitHub CLI (`gh`), signed in.** ClueDiff asks GitHub through it, with your own
  sign-in, which ClueDiff never sees. To set it up, run this in a terminal, then press
  **Refresh**:

  ```sh
  brew install gh
  gh auth login
  ```

- **The repository's whole history,** to open a pull request. In a shallow clone (one
  downloaded without its older commits) you can read the list, and ClueDiff says to run
  `git fetch --unshallow` first.

## Pick one

- **Open** lists the open ones, drafts included: the newest 100 at most.
- **Closed** lists the merged ones and those closed without merging: the 30 updated last.

Up and Down move through the list (Home and End go to the first and the last), and the right
side shows the description of the one selected. To open one, click it, or press Enter or the
Right arrow.

**Pull requests**, at the top of the panel, takes you back to the list, and so does Esc
in the left panel. The GitHub icon next to it, **Open in GitHub**, opens the pull request in your browser.

## Overview

**Overview** shows the title, who wants to merge which branch into which, the description and
the list of commits. Click a commit to see what it changed.

Links in a description can't be clicked: hold the pointer over one to see its address. A
picture shows as its name.

## The whole pull request, or one commit

Under **Overview** are the files the pull request changes. Click one to read its diff.

The dropdown above the files starts at all of them, for example **All 4 commits**. Pick a
commit to see only what it changed, or step through them, oldest first, with the two arrows
next to the dropdown. **All commits**, under it, takes you back to the whole pull request. The
dropdown holds the newest 250 commits at most.

A pull request with a single commit has no dropdown: you always see the whole of it.

**A and B are labels here,** not dropdowns:

- for the whole pull request, A is the branch it goes into, at the commit where the work
  split off, and B is the pull request's newest commit;
- for one commit, B is that commit and A the one before it.

Files and History keep the A and B you had there.

## Ask why

Select lines and press **Ask why**, as in [any diff](ask-why.md). For the whole pull request,
its title and description are sent instead of a commit message, because that is where people
write the reason. A long one is cut, and hidden comments are left out. For one commit, that
commit's message is sent. [What Ask why sends](what-ask-why-sends.md) lists the rest.

## New commits

A **Refresh** never changes the diff you're reading. If the pull request has new commits, a
line above the diff says so, with **Show it**.

## When ClueDiff asks GitHub

- **For the list:** when you open this view, when you switch between **Open** and
  **Closed**, and when you press **Refresh** (⌘R) while the view shows. Never on its own.
- **For the commits:** when you open a pull request, when you press **Show it** for its new
  commits, and when you press **Try again** after a download that failed. Git downloads the
  commits your repository doesn't have, with GitHub CLI's sign-in, into a folder of
  ClueDiff's own that it deletes later. It writes nothing to your repository.

  So that only those commits travel, git tells GitHub the ids of commits your repository
  already has from its remotes, whichever site they're on. It never sends your files, or the
  ids of commits you haven't pushed.
