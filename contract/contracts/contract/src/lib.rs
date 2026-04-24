#![no_std]

use soroban_sdk::{
    contract, contractimpl, contracttype, symbol_short,
    Address, Env, Map, String, Symbol, Vec,
    token::Client as TokenClient,
};

// ─── Storage Keys ────────────────────────────────────────────────────────────

const OWNER: Symbol        = symbol_short!("OWNER");
const ORACLE: Symbol       = symbol_short!("ORACLE");
const TRIGGERED: Symbol    = symbol_short!("TRIGGERED");
const LAST_PING: Symbol    = symbol_short!("LAST_PING");
const TIMEOUT: Symbol      = symbol_short!("TIMEOUT");
const BENEFICIARY: Symbol  = symbol_short!("BENE");
const ALLOC: Symbol        = symbol_short!("ALLOC");

// ─── Data Structures ─────────────────────────────────────────────────────────

/// A single beneficiary entry stored on-chain.
#[contracttype]
#[derive(Clone, Debug)]
pub struct Beneficiary {
    /// Human-readable name (max 32 bytes, stored as Soroban String)
    pub name:    String,
    /// Stellar address that will receive the asset share
    pub address: Address,
    /// Basis-point share of each asset (100 bp = 1 %; total must equal 10 000)
    pub share_bp: u32,
}

/// Per-asset allocation record (token address → amount deposited).
#[contracttype]
#[derive(Clone, Debug)]
pub struct AssetAlloc {
    pub token:  Address,
    pub amount: i128,
}

// ─── Contract ────────────────────────────────────────────────────────────────

#[contract]
pub struct DigitalWill;

#[contractimpl]
impl DigitalWill {

    // ── Initialisation ───────────────────────────────────────────────────────

    /// Deploy and configure the will.
    ///
    /// * `owner`   – The testator; only they can ping, deposit, and edit beneficiaries.
    /// * `oracle`  – Trusted address allowed to declare the owner deceased.
    /// * `timeout` – Inactivity window in ledgers (≈5 s / ledger).
    ///               If `owner` does not call `ping` within this window, the
    ///               oracle *or* any beneficiary may trigger distribution.
    pub fn initialize(
        env:     Env,
        owner:   Address,
        oracle:  Address,
        timeout: u32,
    ) {
        // Prevent re-initialisation
        if env.storage().instance().has(&OWNER) {
            panic!("already initialised");
        }

        owner.require_auth();

        env.storage().instance().set(&OWNER,     &owner);
        env.storage().instance().set(&ORACLE,    &oracle);
        env.storage().instance().set(&TIMEOUT,   &timeout);
        env.storage().instance().set(&TRIGGERED, &false);
        env.storage().instance().set(&LAST_PING, &env.ledger().sequence());

        // Initialise empty maps
        let beneficiaries: Vec<Beneficiary> = Vec::new(&env);
        let allocations:   Vec<AssetAlloc>  = Vec::new(&env);
        env.storage().instance().set(&BENEFICIARY, &beneficiaries);
        env.storage().instance().set(&ALLOC,       &allocations);

        env.events().publish(
            (symbol_short!("init"),),
            (owner, oracle, timeout),
        );
    }

    // ── Owner heartbeat ──────────────────────────────────────────────────────

    /// Owner calls this periodically to prove they are still alive.
    /// Resets the inactivity clock.
    pub fn ping(env: Env) {
        let owner: Address = env.storage().instance().get(&OWNER).unwrap();
        owner.require_auth();
        Self::assert_not_triggered(&env);

        let seq = env.ledger().sequence();
        env.storage().instance().set(&LAST_PING, &seq);

        env.events().publish((symbol_short!("ping"),), seq);
    }

    // ── Beneficiary management ───────────────────────────────────────────────

    /// Add or replace a beneficiary.
    /// Duplicate addresses are rejected.
    /// After all additions, call `validate_shares` to confirm shares sum to 10 000 bp.
    pub fn add_beneficiary(
        env:      Env,
        name:     String,
        addr:     Address,
        share_bp: u32,
    ) {
        let owner: Address = env.storage().instance().get(&OWNER).unwrap();
        owner.require_auth();
        Self::assert_not_triggered(&env);

        if share_bp == 0 || share_bp > 10_000 {
            panic!("share_bp must be 1..10000");
        }

        let mut list: Vec<Beneficiary> =
            env.storage().instance().get(&BENEFICIARY).unwrap();

        // Reject duplicate addresses
        for b in list.iter() {
            if b.address == addr {
                panic!("beneficiary already exists");
            }
        }

        list.push_back(Beneficiary { name: name.clone(), address: addr.clone(), share_bp });
        env.storage().instance().set(&BENEFICIARY, &list);

        env.events().publish(
            (symbol_short!("addBene"),),
            (name, addr, share_bp),
        );
    }

    /// Remove a beneficiary by their Stellar address.
    pub fn remove_beneficiary(env: Env, addr: Address) {
        let owner: Address = env.storage().instance().get(&OWNER).unwrap();
        owner.require_auth();
        Self::assert_not_triggered(&env);

        let mut list: Vec<Beneficiary> =
            env.storage().instance().get(&BENEFICIARY).unwrap();

        let mut idx_opt: Option<u32> = None;
        for (i, b) in list.iter().enumerate() {
            if b.address == addr {
                idx_opt = Some(i as u32);
                break;
            }
        }

        match idx_opt {
            None    => panic!("beneficiary not found"),
            Some(i) => { list.remove(i); }
        }

        env.storage().instance().set(&BENEFICIARY, &list);
        env.events().publish((symbol_short!("rmBene"),), addr);
    }

    /// Validate that beneficiary shares sum to exactly 10 000 basis points.
    /// Call this after finalising the beneficiary list.
    pub fn validate_shares(env: Env) -> bool {
        let list: Vec<Beneficiary> =
            env.storage().instance().get(&BENEFICIARY).unwrap();

        let total: u32 = list.iter().map(|b| b.share_bp).sum();
        total == 10_000
    }

    // ── Asset management ─────────────────────────────────────────────────────

    /// Owner deposits `amount` of `token` into the contract.
    /// The contract must already be approved as a spender on the token.
    pub fn deposit(env: Env, token: Address, amount: i128) {
        let owner: Address = env.storage().instance().get(&OWNER).unwrap();
        owner.require_auth();
        Self::assert_not_triggered(&env);

        if amount <= 0 {
            panic!("amount must be positive");
        }

        // Transfer from owner → contract
        let client = TokenClient::new(&env, &token);
        client.transfer(&owner, &env.current_contract_address(), &amount);

        // Record allocation
        let mut allocs: Vec<AssetAlloc> =
            env.storage().instance().get(&ALLOC).unwrap();

        // Accumulate if token already exists
        let mut found = false;
        for i in 0..allocs.len() {
            let mut a = allocs.get(i).unwrap();
            if a.token == token {
                a.amount += amount;
                allocs.set(i, a);
                found = true;
                break;
            }
        }
        if !found {
            allocs.push_back(AssetAlloc { token: token.clone(), amount });
        }

        env.storage().instance().set(&ALLOC, &allocs);
        env.events().publish((symbol_short!("deposit"),), (token, amount));
    }

    /// Owner withdraws an asset before the will is triggered.
    pub fn withdraw(env: Env, token: Address, amount: i128) {
        let owner: Address = env.storage().instance().get(&OWNER).unwrap();
        owner.require_auth();
        Self::assert_not_triggered(&env);

        let client = TokenClient::new(&env, &token);
        client.transfer(&env.current_contract_address(), &owner, &amount);

        // Reduce recorded allocation
        let mut allocs: Vec<AssetAlloc> =
            env.storage().instance().get(&ALLOC).unwrap();

        for i in 0..allocs.len() {
            let mut a = allocs.get(i).unwrap();
            if a.token == token {
                if a.amount < amount {
                    panic!("insufficient recorded balance");
                }
                a.amount -= amount;
                allocs.set(i, a);
                break;
            }
        }

        env.storage().instance().set(&ALLOC, &allocs);
        env.events().publish((symbol_short!("withdraw"),), (token, amount));
    }

    // ── Death oracle / timeout trigger ───────────────────────────────────────

    /// The oracle explicitly declares the owner deceased.
    /// Immediately enables distribution.
    pub fn oracle_declare_death(env: Env) {
        let oracle: Address = env.storage().instance().get(&ORACLE).unwrap();
        oracle.require_auth();
        Self::assert_not_triggered(&env);

        env.storage().instance().set(&TRIGGERED, &true);
        env.events().publish((symbol_short!("death"),), symbol_short!("oracle"));
    }

    /// Anyone may call this once the inactivity timeout has elapsed.
    /// No auth required — the passage of time is sufficient proof.
    pub fn trigger_timeout(env: Env) {
        Self::assert_not_triggered(&env);

        let last_ping: u32 = env.storage().instance().get(&LAST_PING).unwrap();
        let timeout:   u32 = env.storage().instance().get(&TIMEOUT).unwrap();
        let current        = env.ledger().sequence();

        if current < last_ping + timeout {
            panic!("timeout has not elapsed yet");
        }

        env.storage().instance().set(&TRIGGERED, &true);
        env.events().publish((symbol_short!("death"),), symbol_short!("timeout"));
    }

    // ── Distribution ─────────────────────────────────────────────────────────

    /// Distribute all assets to beneficiaries according to their basis-point shares.
    /// Can be called by anyone once the will has been triggered.
    /// Dust (rounding remainders) stays in the contract.
    pub fn distribute(env: Env) {
        let triggered: bool = env.storage().instance().get(&TRIGGERED).unwrap();
        if !triggered {
            panic!("will not yet triggered");
        }

        let beneficiaries: Vec<Beneficiary> =
            env.storage().instance().get(&BENEFICIARY).unwrap();

        if beneficiaries.is_empty() {
            panic!("no beneficiaries");
        }

        let allocs: Vec<AssetAlloc> =
            env.storage().instance().get(&ALLOC).unwrap();

        let contract = env.current_contract_address();

        for alloc in allocs.iter() {
            if alloc.amount <= 0 {
                continue;
            }
            let client = TokenClient::new(&env, &alloc.token);

            for b in beneficiaries.iter() {
                // Integer arithmetic: (amount * share_bp) / 10_000
                let payout = (alloc.amount * b.share_bp as i128) / 10_000_i128;
                if payout > 0 {
                    client.transfer(&contract, &b.address, &payout);
                    env.events().publish(
                        (symbol_short!("payout"),),
                        (b.address.clone(), alloc.token.clone(), payout),
                    );
                }
            }
        }

        // Zero out allocations
        let empty: Vec<AssetAlloc> = Vec::new(&env);
        env.storage().instance().set(&ALLOC, &empty);
    }

    // ── Read-only views ──────────────────────────────────────────────────────

    pub fn get_owner(env: Env) -> Address {
        env.storage().instance().get(&OWNER).unwrap()
    }

    pub fn get_oracle(env: Env) -> Address {
        env.storage().instance().get(&ORACLE).unwrap()
    }

    pub fn is_triggered(env: Env) -> bool {
        env.storage().instance().get(&TRIGGERED).unwrap_or(false)
    }

    pub fn get_last_ping(env: Env) -> u32 {
        env.storage().instance().get(&LAST_PING).unwrap_or(0)
    }

    pub fn get_timeout(env: Env) -> u32 {
        env.storage().instance().get(&TIMEOUT).unwrap_or(0)
    }

    pub fn get_beneficiaries(env: Env) -> Vec<Beneficiary> {
        env.storage().instance().get(&BENEFICIARY).unwrap_or(Vec::new(&env))
    }

    pub fn get_allocations(env: Env) -> Vec<AssetAlloc> {
        env.storage().instance().get(&ALLOC).unwrap_or(Vec::new(&env))
    }

    // ── Internal helpers ─────────────────────────────────────────────────────

    fn assert_not_triggered(env: &Env) {
        let triggered: bool = env.storage().instance().get(&TRIGGERED).unwrap_or(false);
        if triggered {
            panic!("will already triggered – no changes allowed");
        }
    }
}