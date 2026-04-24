# 🌟 Digital Will — Soroban Smart Contract on Stellar

> **Trustlessly distribute your assets to named beneficiaries upon death, powered by a configurable oracle and a time-based dead-man's-switch on the Stellar blockchain.**

---

## 📖 Project Description

**Digital Will** is a self-custodial estate-planning smart contract written in Rust for the [Soroban](https://soroban.stellar.org/) smart contract platform on [Stellar](https://stellar.org/).

Traditional wills depend on lawyers, courts, and intermediaries — processes that can take months, cost thousands, and introduce human error or fraud. Digital Will removes all of that. The testator (owner) locks assets on-chain, assigns beneficiaries with percentage shares, and designates a trusted **death oracle** (a person, institution, or off-chain service). When the oracle declares the owner deceased — *or* when the owner simply stops responding within a configurable inactivity window — the contract autonomously releases all assets to the named beneficiaries, proportionally and instantly.

No executors. No probate. No delay.

---

## 🔧 What It Does

```
Owner deploys contract
       │
       ▼
Owner configures beneficiaries + shares (basis points)
       │
       ▼
Owner deposits assets (any Stellar token / SAC)
       │
       ▼
Owner pings periodically to prove they are alive
       │
       ├─── Oracle declares death   ──────────────────────┐
       │                                                   │
       └─── Inactivity timeout expires (no ping) ─────────┤
                                                           │
                                                           ▼
                                               distribute() called by anyone
                                                           │
                                                           ▼
                                         Beneficiaries receive their shares
```

1. **Deploy & Initialise** — The owner deploys the contract, sets the oracle address, and configures an inactivity timeout (in ledger sequences).
2. **Add Beneficiaries** — The owner registers beneficiaries by name and Stellar address, assigning each a **basis-point share** (100 bp = 1 %; shares must total 10 000 bp = 100 %).
3. **Deposit Assets** — The owner deposits any SAC-compatible Stellar token into the contract. Multiple assets can be held simultaneously.
4. **Stay Alive** — The owner calls `ping()` regularly to reset the inactivity clock.
5. **Trigger** — The will is triggered by either:
   - The **oracle** calling `oracle_declare_death()`, or
   - Anyone calling `trigger_timeout()` once the inactivity window has elapsed.
6. **Distribute** — Anyone can call `distribute()` after the will is triggered. Assets flow to beneficiaries automatically, proportionally, and atomically.

---

## ✨ Features

### 🔐 Dual-Trigger Death Detection
Two independent paths can activate the will — neither can be blocked by the other:

| Trigger | Who calls it | When |
|---|---|---|
| **Oracle declaration** | Trusted oracle address | Whenever oracle confirms death |
| **Inactivity timeout** | Anyone | After owner misses pings for `timeout` ledgers |

This eliminates single points of failure: if the oracle is unavailable, the timeout ensures assets are never permanently locked.

---

### 👥 Named Beneficiaries with Basis-Point Shares
- Each beneficiary has a **human-readable name** stored on-chain alongside their Stellar address.
- Shares are expressed in **basis points** (1 bp = 0.01 %), giving fine-grained control up to two decimal places of a percent.
- `validate_shares()` lets the owner confirm the list is correctly balanced before finalising.
- Beneficiaries can be **added or removed** at any time before the will is triggered.

---

### 💰 Multi-Asset Support
- Deposit any token that implements the **Stellar Asset Contract (SAC)** interface.
- Multiple different tokens can be held simultaneously — e.g. XLM, USDC, and a custom governance token.
- Each asset is tracked individually; distribution iterates over all assets for each beneficiary.

---

### ⏱️ Configurable Inactivity Window
- The timeout is set in **ledger sequence numbers** at deploy time (Stellar produces ~1 ledger every 5 seconds).
- Example: `timeout = 6_048_000` ≈ 1 year of inactivity.
- The owner can reset the clock at any time by calling `ping()`.

---

### 🔒 Immutable After Trigger
Once the will is triggered, **no further changes are possible**:
- No new beneficiaries can be added.
- No withdrawals by the owner.
- The owner cannot "revive" the contract.

This guarantees that once the death event is recognised, the estate is protected from interference.

---

### 📢 Full On-Chain Event Log
Every significant action emits a Soroban event:

| Event | Data |
|---|---|
| `init` | owner, oracle, timeout |
| `ping` | current ledger sequence |
| `addBene` | name, address, share_bp |
| `rmBene` | address |
| `deposit` | token, amount |
| `withdraw` | token, amount |
| `death` | trigger source (`oracle` / `timeout`) |
| `payout` | beneficiary address, token, amount |

Off-chain indexers, wallets, or notification services can listen to these events to provide real-time updates to all parties.

---

### 🧪 Comprehensive Test Suite
The contract ships with a full Soroban test suite covering:
- Initialisation & double-init guard
- Ping / heartbeat updates
- Beneficiary add, remove, and share validation
- Deposit & withdrawal accounting
- Oracle-declared death
- Timeout-based trigger (including premature-trigger guard)
- **Full end-to-end distribution flow** with balance assertions on the token contract

---

## 🗂️ Project Structure

```
digital-will/
├── Cargo.toml           # Workspace & dependency configuration
└── src/
    ├── lib.rs           # Contract implementation
    └── test.rs          # Unit & integration tests
```

---

## 🚀 Getting Started

### Prerequisites

```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Add the WASM target
rustup target add wasm32-unknown-unknown

# Install the Stellar CLI
cargo install --locked stellar-cli --features opt
```

### Build

```bash
stellar contract build
# Output: target/wasm32-unknown-unknown/release/digital_will.wasm
```

### Test

```bash
cargo test
```

### Deploy to Testnet

```bash
# Fund a testnet account
stellar keys generate --global testator --network testnet --fund

# Deploy
stellar contract deploy \
  --wasm target/wasm32-unknown-unknown/release/digital_will.wasm \
  --source testator \
  --network testnet
```

### Initialise

```bash
stellar contract invoke \
  --id <CONTRACT_ID> \
  --source testator \
  --network testnet \
  -- initialize \
  --owner  <OWNER_ADDRESS> \
  --oracle <ORACLE_ADDRESS> \
  --timeout 6048000
```

---

## 🔑 Contract Interface (Public Methods)

| Method | Auth required | Description |
|---|---|---|
| `initialize(owner, oracle, timeout)` | owner | One-time setup |
| `ping()` | owner | Reset inactivity clock |
| `add_beneficiary(name, addr, share_bp)` | owner | Register a beneficiary |
| `remove_beneficiary(addr)` | owner | Remove a beneficiary |
| `validate_shares()` | — | Returns `true` if shares sum to 10 000 bp |
| `deposit(token, amount)` | owner | Lock assets in the contract |
| `withdraw(token, amount)` | owner | Reclaim assets (pre-trigger only) |
| `oracle_declare_death()` | oracle | Trigger the will immediately |
| `trigger_timeout()` | anyone | Trigger after inactivity window |
| `distribute()` | anyone | Send assets to beneficiaries |
| `get_owner()` | — | View owner address |
| `get_oracle()` | — | View oracle address |
| `is_triggered()` | — | View trigger status |
| `get_last_ping()` | — | View last heartbeat ledger |
| `get_timeout()` | — | View inactivity window |
| `get_beneficiaries()` | — | View beneficiary list |
| `get_allocations()` | — | View deposited assets |

---

## ⚠️ Security Considerations

- **Oracle trust** — The oracle is a privileged role. Choose a trustworthy entity (a lawyer, a multi-sig, or a decentralised oracle network). Compromise of the oracle address allows premature triggering.
- **Timeout sizing** — Set the timeout long enough that the owner will not accidentally miss it due to illness or travel, but short enough to not lock funds indefinitely.
- **Share validation** — Always call `validate_shares()` before considering your will finalised. Distributing with shares that don't sum to 10 000 bp will leave dust or under-distribute.
- **Token approval** — Before calling `deposit`, approve the contract as a spender on the token contract (`token.approve(owner, contract_id, amount, ...)`).

---

## 📜 License

MIT — see [LICENSE](LICENSE) for details.

---

## 🤝 Contributing

Pull requests are welcome. For major changes, please open an issue first to discuss what you would like to change. Ensure all tests pass before submitting.

```bash
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```
wallet address:GBX35D3OR25XTKBYSMVDHHQYN4PWRHZ6ROIVVVLJ6RPXU6PLXPVMJ76I

comtract address:CAOPHEH257UX4IWASRJDY3Z76PQJTI3XSOCZX3F2ICJ5ZF67Z6SB6XIS

https://stellar.expert/explorer/testnet/contract/CAOPHEH257UX4IWASRJDY3Z76PQJTI3XSOCZX3F2ICJ5ZF67Z6SB6XIS

<img width="1912" height="1092" alt="image" src="https://github.com/user-attachments/assets/f19afb8d-91d5-4f1a-a487-7f9413d52853" />


