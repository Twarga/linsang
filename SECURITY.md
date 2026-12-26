# Security & Compliance Policy

## Privacy Guarantees

- **Zero telemetry:** Neither `linsangd` nor `Linsang Studio` sends analytics, crash dumps, or user prompts to Twarga AI Labs or third-party servers.
- **Air-gapped by default:** Network access and host filesystem access are disabled unless the user explicitly mounts a permissioned `.lnsg-bridge` module (e.g., `WebBridge` or a folder-jailed `FolderBridge`).
- **BLAKE3 integrity verification:** Every `.lnsg` pack is hashed with BLAKE3 in its 128-byte `ZeroPackHeader` and section table. Unverified or tampered packs are refused before `mmap` execution.
- **Sandboxed scripting:** Optional cartridge logic runs inside an embedded Luau VM (`mlua`) with strict memory limits and instruction budgets.

## Terms-of-Service (TOS) Firewall

This repository enforces a hard, code-level TOS firewall via `tools/labctl.py`:

- Tasks categorized as `ml_data`, `ml_reward`, or `ml_train` are **strictly forbidden** from dispatching to `codex`, `commandcode`, `gemini`, `antigravity`, or `claude`.
- All dataset preparation, fine-tuning, RL reward scoring, and probe-head training run exclusively on `colab` or `tlab` using public open-license datasets, deterministic Rust verifiers, and open-weight models.
- Rate limits and 5-hour subscription windows are respected without retry loops or quota bypassing.

## Reporting Vulnerabilities

Open a private security advisory or report details to Twarga AI Labs maintainers before public disclosure. Do not include secrets or personal data in public issues.
