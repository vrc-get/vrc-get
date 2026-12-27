# Contributing

First, thank you for considering contributing to this project.

This project consists of multiple projects.
Each project may have its own contribution guidelines, so please read the `CONTRIBUTING.md` file in the project folder.

- [vrc-get CLI](vrc-get/CONTRIBUTING.md) (not available yet)
- [vrc-get GUI](vrc-get-gui/CONTRIBUTING.md)
- [vrc-get VPM](vrc-get-vpm/CONTRIBUTING.md) (not available yet)

## Using AI tools

You are welcome to use AI tools (LLMs, coding agents, machine translation, and so on) to contribute to this project.

However, once you submit code, a pull request, an issue, or a comment, it is your contribution, not your AI's.
You submit it under your name, so please take responsibility for it as if you wrote it yourself.
You don't have to tell us whether or how you used AI tools.

In practice, this means the following.

### Code

- Read and understand all changes in your pull request before submitting it.
  If you cannot explain why a change is needed, please don't submit it.
- This includes translations. Machine translation is fine only for languages you can read.
  See [Localizing](vrc-get-gui/CONTRIBUTING.md#localizing) for details.

### Issues, pull request descriptions, and comments

- Write what you actually want to say. Using AI to translate or polish your text is fine, and writing in your own language is also welcome.
- Clearly distinguish between confirmed facts and unverified information, including guesses and suggestions from AI tools.
  For example, "An AI tool suggested that this might be the cause, but I haven't verified it."
  If you have verified the information, you don't have to mention AI.
- Keep it short and informative. Please don't include sections that give no useful information to readers,
  such as a "Testing" section that only says "tested".

### Autonomous agents

Pull requests, issues, and comments submitted by AI agents without prior human review are not accepted,
because no one takes responsibility for them.
Using an agent is fine as long as you review its output before submitting it and take responsibility for it.

Maintainers may use GitHub Copilot coding agent on this repository.
Since it can only be started by people with write access to this repository,
we treat its pull requests as work in progress by the maintainer who started the agent,
just as if the maintainer were running an agent locally.
The maintainer is responsible for reviewing the result before merging.

## Setup development environment

### System configuration requirements

This project is generally based on Rust, so you need to install Rust to work with this project.

Please refer to the [Rust installation guide](https://www.rust-lang.org/tools/install) to install Rust if you don't have it.

This project is constantly updated to the latest stable version of Rust,\
so it is recommended to install with rustup and update it regularly.

Not only Rust, some projects may require additional dependencies.

For ALCOM, you need to install Node.js >=20 supported and npm for building the frontend.

Please refer to the [Node.js installation guide](https://nodejs.org/en/download/) to install Node.js if you don't have it.

### Clonging requirements

To set up your project, use the following commands.

```bash
git clone https://github.com/vrc-get/vrc-get.git
# or
git clone --recurse-submodules https://github.com/vrc-get/vrc-get.git
```

You can work on any OS system, but this repository generally uses Symbolic Links.

For Windows machines, you may need to set up so your current user can create symbolic links.
Please refer to git-for-windows documentation page <https://github.com/git-for-windows/git/wiki/Symbolic-Links>
