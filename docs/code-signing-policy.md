# Code signing policy

TotalFloat is applying to [SignPath Foundation](https://signpath.org) for free code signing of its Windows program. SignPath Foundation hasn't accepted the project yet, and TotalFloat's Windows program isn't signed today. Windows may warn about it, as [Install](guide/install.md#windows) describes. This page will change when signed releases ship.

## The arrangement TotalFloat is applying for

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

## What TotalFloat is asking to have signed

- `totalfloat.exe` in the Windows download, `totalfloat-x86_64-pc-windows-msvc.zip`.
- `totalfloat.exe` inside the Claude Desktop extension, `totalfloat-x86_64-pc-windows-msvc.mcpb`. The `.mcpb` file itself stays unsigned.

Each release is built by the release workflow in the [TotalFloat repository](https://github.com/ijd5004/totalfloat) on GitHub Actions, from the tagged commit. [Releasing](RELEASING.md) describes the build and its checks.

## Team roles

| Role | What it means | Who |
|---|---|---|
| Authors | Trusted to change the source code without further review | `@ijd5004` |
| Reviewers | Review every change from anyone else before it's merged | `@ijd5004` |
| Approvers | Once signing is in place, approve each request to sign a release | `@ijd5004` |

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

- The local app (`totalfloat serve`) listens only on `127.0.0.1`, so only programs on the same computer can reach it, and its pages load nothing from anywhere else.
- The MCP server talks to the agent that started it over standard input and output.
- The install commands download TotalFloat from GitHub when you run them. Downloads from GitHub are covered by [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

When an AI agent such as Claude uses TotalFloat, the agent may send the schedule details TotalFloat gives it to the model it runs on. If that model is hosted, its provider receives them under the provider's privacy policy, or under your organization's agreement with the provider. For Claude, [Anthropic's privacy policy](https://www.anthropic.com/legal/privacy) covers individual accounts, and a business account's agreement with Anthropic covers that account.

## Check a download today

`SHA256SUMS` in each release lists the SHA-256 of each archive, extension and SBOM the release workflow built. On Linux, in the folder holding your download and `SHA256SUMS`, run:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

On Windows, [Install by hand](guide/install.md#windows) has the PowerShell line.

Each of those files also has a build provenance attestation. With the [GitHub CLI](https://cli.github.com), run, for example:

```sh
gh attestation verify totalfloat-x86_64-pc-windows-msvc.zip --repo ijd5004/totalfloat
```

## Uninstall

[Install, Uninstall](guide/install.md#uninstall) has the steps for Linux, Windows and the Claude Desktop extension.

## Report a problem

To report a security problem, follow [SECURITY.md](../SECURITY.md).
