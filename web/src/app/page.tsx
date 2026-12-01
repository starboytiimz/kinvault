"use client";

import React, { useState } from "react";
import { computeRemainingAllowance, formatUsdc, MemberAllowanceView, STROOPS_PER_UNIT } from "../lib/kinvault";
import {
  buildFreezeCall,
  buildFundCall,
  buildReleaseBonusCall,
  buildSetMemberCall,
  buildWithdrawCall,
  ContractCallSpec,
  fetchVaultSummaryRpc,
  submitContractCall,
  TESTNET_CONFIG,
} from "../lib/soroban";
import { signTransactionWithFreighter } from "../lib/wallet";
import { WalletConnectBar } from "../components/WalletConnectBar";
import { VaultStatsBanner } from "../components/VaultStatsBanner";

interface ReceiptItem {
  id: string;
  action: string;
  summary: string;
  callSpec: ContractCallSpec;
  timestamp: string;
  txHash?: string;
  explorerUrl?: string;
  broadcastError?: string;
}

const INITIAL_MEMBERS: MemberAllowanceView[] = [
  {
    member: "GB5X7K2M...TUITION",
    label: "University Tuition & Books",
    capPerPeriodStroops: 150n * STROOPS_PER_UNIT,
    periodSeconds: 7 * 86400,
    periodStartUnix: Math.floor(Date.now() / 1000) - 2 * 86400,
    withdrawnInPeriodStroops: 60n * STROOPS_PER_UNIT,
    bonusBalanceStroops: 25n * STROOPS_PER_UNIT,
    paused: false,
  },
  {
    member: "GD9K3P8Q...GROCERIES",
    label: "Household Groceries",
    capPerPeriodStroops: 200n * STROOPS_PER_UNIT,
    periodSeconds: 7 * 86400,
    periodStartUnix: Math.floor(Date.now() / 1000) - 1 * 86400,
    withdrawnInPeriodStroops: 45n * STROOPS_PER_UNIT,
    bonusBalanceStroops: 0n,
    paused: false,
  },
];

export default function KinVaultDashboard() {
  const [activeTab, setActiveTab] = useState<"parent" | "member" | "receipts">("parent");
  const [frozen, setFrozen] = useState(false);
  const [vaultBalance, setVaultBalance] = useState<bigint>(1250n * STROOPS_PER_UNIT);
  const [members, setMembers] = useState<MemberAllowanceView[]>(INITIAL_MEMBERS);
  const [receipts, setReceipts] = useState<ReceiptItem[]>([]);
  const [fundInput, setFundInput] = useState("100");
  const [newAddr, setNewAddr] = useState("");
  const [newLabel, setNewLabel] = useState("Healthcare & Pharmacy");
  const [newCap, setNewCap] = useState("75");
  const [newPeriodDays, setNewPeriodDays] = useState("7");
  const [withdrawAmounts, setWithdrawAmounts] = useState<Record<string, string>>({});
  const [statusBanner, setStatusBanner] = useState<string | null>(null);

  const contractId = TESTNET_CONFIG.contractId || "CKINVAULT_TESTNET_DEMO";
  const adminAddr = "GADMIN...HOUSEHOLD";

  function pushReceipt(action: string, summary: string, callSpec: ContractCallSpec) {
    setReceipts((prev) => [
      {
        id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        action,
        summary,
        callSpec,
        timestamp: new Date().toLocaleTimeString(),
      },
      ...prev,
    ]);
    setStatusBanner(summary);
  }

  function handleFundVault(e: React.FormEvent) {
    e.preventDefault();
    const stroops = BigInt(Math.round(Number(fundInput) * 1e7));
    if (stroops <= 0n) {
      setStatusBanner("Enter a positive USDC deposit amount.");
      return;
    }
    const spec = buildFundCall(contractId, adminAddr, stroops);
    setVaultBalance((b) => b + stroops);
    pushReceipt("fund", `Queued Soroban fund(${formatUsdc(stroops)}) into household vault.`, spec);
  }

  function handleAddMember(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = newAddr.trim() || `GNEW${Date.now().toString().slice(-4)}...FAMILY`;
    const capStroops = BigInt(Math.round(Number(newCap) * 1e7));
    const periodSeconds = Math.max(1, Number(newPeriodDays)) * 86400;
    const spec = buildSetMemberCall(contractId, adminAddr, trimmed, newLabel, capStroops, periodSeconds);
    setMembers((prev) => [
      ...prev,
      {
        member: trimmed,
        label: newLabel,
        capPerPeriodStroops: capStroops,
        periodSeconds,
        periodStartUnix: Math.floor(Date.now() / 1000),
        withdrawnInPeriodStroops: 0n,
        bonusBalanceStroops: 0n,
        paused: false,
      },
    ]);
    setNewAddr("");
    pushReceipt("set_member", `Added ${newLabel} (${formatUsdc(capStroops)} / ${newPeriodDays}d).`, spec);
  }

  function handleToggleFreeze() {
    const next = !frozen;
    const spec = buildFreezeCall(contractId, adminAddr, next);
    setFrozen(next);
    pushReceipt("set_frozen", next ? "Emergency vault freeze enabled." : "Vault unfrozen and active.", spec);
  }

  function handleReleaseBonus(memberAddr: string, bonusUsdc: number) {
    const bonusStroops = BigInt(Math.round(bonusUsdc * 1e7));
    const spec = buildReleaseBonusCall(contractId, adminAddr, memberAddr, bonusStroops);
    setMembers((prev) =>
      prev.map((m) =>
        m.member === memberAddr ? { ...m, bonusBalanceStroops: m.bonusBalanceStroops + bonusStroops } : m
      )
    );
    pushReceipt("release_bonus", `Released ${formatUsdc(bonusStroops)} bonus to ${memberAddr}.`, spec);
  }

  function handleMemberWithdraw(member: MemberAllowanceView) {
    if (frozen) {
      setStatusBanner("Vault is frozen: withdrawals are blocked.");
      return;
    }
    const raw = withdrawAmounts[member.member] ?? "25";
    const stroops = BigInt(Math.round(Number(raw) * 1e7));
    const avail = computeRemainingAllowance(member, Math.floor(Date.now() / 1000));
    if (stroops <= 0n || stroops > avail || stroops > vaultBalance) {
      setStatusBanner(`Invalid withdraw amount (available: ${formatUsdc(avail)}).`);
      return;
    }
    const spec = buildWithdrawCall(contractId, member.member, stroops);
    setVaultBalance((b) => b - stroops);
    setMembers((prev) =>
      prev.map((m) =>
        m.member === member.member
          ? { ...m, withdrawnInPeriodStroops: m.withdrawnInPeriodStroops + stroops }
          : m
      )
    );
    pushReceipt("withdraw", `${member.label} withdrew ${formatUsdc(stroops)} USDC.`, spec);
  }

  return (
    <main style={{ maxWidth: 900, margin: "2rem auto", fontFamily: "system-ui, sans-serif", padding: "0 1rem" }}>
      <header style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "1rem" }}>
        <div>
          <h1 style={{ margin: 0 }}>KinVault</h1>
          <p style={{ margin: "0.25rem 0 0", color: "#475569" }}>
            Programmable Family Allowance &amp; Diaspora Household USDC Vault on Soroban
          </p>
        </div>
        <div style={{ display: "flex", gap: "0.5rem" }}>
          <button
            type="button"
            aria-label="Sync on-chain vault summary from Soroban RPC"
            onClick={async () => {
              const res = await fetchVaultSummaryRpc(TESTNET_CONFIG, adminAddr);
              setStatusBanner(
                res.live
                  ? `Synced live Soroban RPC ledger #${res.latestLedger}.`
                  : `RPC sync status: ${res.reason ?? "offline demo mode"}`
              );
            }}
            style={{
              padding: "0.55rem 0.9rem",
              borderRadius: 8,
              border: "1px solid #cbd5e1",
              background: "#fff",
              color: "#0f172a",
              cursor: "pointer",
              fontWeight: 600,
            }}
          >
            Sync RPC
          </button>
          <button
            type="button"
            onClick={handleToggleFreeze}
            style={{
              padding: "0.55rem 1rem",
              borderRadius: 8,
              border: "none",
              background: frozen ? "#b91c1c" : "#0f172a",
              color: "#fff",
              cursor: "pointer",
              fontWeight: 600,
            }}
          >
            {frozen ? "Vault Frozen (Unfreeze)" : "Emergency Freeze"}
          </button>
        </div>
      </header>

      <WalletConnectBar />
      <VaultStatsBanner balanceStroops={vaultBalance} memberCount={members.length} frozen={frozen} />

      {statusBanner && (
        <div
          role="status"
          aria-live="polite"
          style={{
            padding: "0.65rem 1rem",
            marginBottom: "1rem",
            borderRadius: 8,
            background: "#f1f5f9",
            border: "1px solid #cbd5e1",
            color: "#0f172a",
            fontSize: "0.9rem",
          }}
        >
          {statusBanner}
        </div>
      )}

      <nav role="tablist" aria-label="KinVault sections" style={{ display: "flex", gap: "0.5rem", marginBottom: "1.25rem", flexWrap: "wrap" }}>
        {(["parent", "member", "receipts"] as const).map((tab) => (
          <button
            key={tab}
            role="tab"
            aria-selected={activeTab === tab}
            onClick={() => setActiveTab(tab)}
            style={{
              padding: "0.5rem 1rem",
              borderRadius: 8,
              border: "1px solid #cbd5e1",
              background: activeTab === tab ? "#0f172a" : "#fff",
              color: activeTab === tab ? "#fff" : "#0f172a",
              cursor: "pointer",
              fontWeight: 600,
            }}
          >
            {tab === "parent"
              ? "Parent Vault Manager"
              : tab === "member"
              ? "Member Withdraw Portal"
              : `Tx Receipts (${receipts.length})`}
          </button>
        ))}
      </nav>

      {activeTab === "parent" && (
        <section style={{ display: "grid", gap: "1rem" }}>
          <form
            onSubmit={handleFundVault}
            style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem", background: "#fff" }}
          >
            <h2 style={{ marginTop: 0, fontSize: "1.05rem" }}>Fund Household Vault (USDC)</h2>
            <div style={{ display: "flex", gap: "0.5rem" }}>
              <input
                type="number"
                value={fundInput}
                onChange={(e) => setFundInput(e.target.value)}
                style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", width: 120 }}
              />
              <button
                type="submit"
                style={{ padding: "0.45rem 1rem", borderRadius: 6, background: "#0369a1", color: "#fff", border: "none", cursor: "pointer" }}
              >
                Deposit USDC
              </button>
            </div>
          </form>

          <form
            onSubmit={handleAddMember}
            style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem", background: "#fff", display: "grid", gap: "0.6rem" }}
          >
            <h2 style={{ margin: 0, fontSize: "1.05rem" }}>Add Family Member Allowance</h2>
            <div style={{ display: "grid", gridTemplateColumns: "2fr 1.5fr 1fr 1fr", gap: "0.5rem" }}>
              <input
                placeholder="Stellar G... Address"
                value={newAddr}
                onChange={(e) => setNewAddr(e.target.value)}
                style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1" }}
              />
              <input
                placeholder="Label (e.g. Tuition)"
                value={newLabel}
                onChange={(e) => setNewLabel(e.target.value)}
                style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1" }}
              />
              <input
                type="number"
                placeholder="Cap USDC"
                value={newCap}
                onChange={(e) => setNewCap(e.target.value)}
                style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1" }}
              />
              <input
                type="number"
                placeholder="Days"
                value={newPeriodDays}
                onChange={(e) => setNewPeriodDays(e.target.value)}
                style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1" }}
              />
            </div>
            <div>
              <button
                type="submit"
                style={{ padding: "0.45rem 1rem", borderRadius: 6, background: "#0f172a", color: "#fff", border: "none", cursor: "pointer" }}
              >
                Register Member
              </button>
            </div>
          </form>

          <div style={{ display: "grid", gap: "0.75rem" }}>
            {members.map((m) => {
              const avail = computeRemainingAllowance(m, Math.floor(Date.now() / 1000));
              return (
                <div
                  key={m.member}
                  style={{
                    border: "1px solid #e2e8f0",
                    borderRadius: 10,
                    padding: "0.9rem 1rem",
                    background: "#fff",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <div>
                    <strong>{m.label}</strong>{" "}
                    <small style={{ color: "#64748b" }}>({m.member})</small>
                    <div style={{ fontSize: "0.85rem", color: "#334155", marginTop: 4 }}>
                      Cap: {formatUsdc(m.capPerPeriodStroops)} / {Math.round(m.periodSeconds / 86400)}d · Bonus:{" "}
                      {formatUsdc(m.bonusBalanceStroops)} · Remaining: <strong>{formatUsdc(avail)}</strong>
                    </div>
                  </div>
                  <button
                    onClick={() => handleReleaseBonus(m.member, 15)}
                    style={{
                      padding: "0.4rem 0.8rem",
                      borderRadius: 6,
                      border: "1px solid #cbd5e1",
                      background: "#f8fafc",
                      cursor: "pointer",
                    }}
                  >
                    +$15 Chore Bonus
                  </button>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {activeTab === "member" && (
        <section style={{ display: "grid", gap: "1rem" }}>
          {members.map((m) => {
            const avail = computeRemainingAllowance(m, Math.floor(Date.now() / 1000));
            const pct = m.capPerPeriodStroops > 0n ? Number((avail * 100n) / (m.capPerPeriodStroops + m.bonusBalanceStroops)) : 0;
            return (
              <div key={m.member} style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem", background: "#fff" }}>
                <div style={{ display: "flex", justifyContent: "space-between", marginBottom: "0.5rem" }}>
                  <strong>{m.label}</strong>
                  <span>{formatUsdc(avail)} available</span>
                </div>
                <div style={{ height: 8, background: "#e2e8f0", borderRadius: 99, overflow: "hidden", marginBottom: "0.75rem" }}>
                  <div style={{ width: `${Math.min(100, pct)}%`, height: "100%", background: "#0369a1" }} />
                </div>
                <div style={{ display: "flex", gap: "0.5rem" }}>
                  <input
                    type="number"
                    value={withdrawAmounts[m.member] ?? "25"}
                    onChange={(e) => setWithdrawAmounts((prev) => ({ ...prev, [m.member]: e.target.value }))}
                    style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", width: 110 }}
                  />
                  <button
                    onClick={() => handleMemberWithdraw(m)}
                    style={{ padding: "0.45rem 0.9rem", borderRadius: 6, background: "#0f172a", color: "#fff", border: "none", cursor: "pointer" }}
                  >
                    Withdraw USDC
                  </button>
                </div>
              </div>
            );
          })}
        </section>
      )}

      {activeTab === "receipts" && (
        <section style={{ display: "grid", gap: "0.75rem" }}>
          {receipts.length === 0 ? (
            <p style={{ color: "#64748b" }}>No Soroban invocations queued yet. Use Parent or Member tabs to build calls.</p>
          ) : (
            receipts.map((r) => (
              <div key={r.id} style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "0.85rem 1rem", background: "#fff" }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <strong>{r.action}</strong>
                  <div style={{ display: "flex", gap: "0.5rem", alignItems: "center" }}>
                    <small style={{ color: "#64748b" }}>{r.timestamp}</small>
                    <button
                      onClick={async () => {
                        try {
                          const res = await submitContractCall(TESTNET_CONFIG, r.callSpec, signTransactionWithFreighter);
                          setReceipts((prev) =>
                            prev.map((item) =>
                              item.id === r.id
                                ? { ...item, txHash: res.txHash, explorerUrl: res.explorerUrl, broadcastError: res.error }
                                : item
                            )
                          );
                        } catch (err) {
                          setReceipts((prev) =>
                            prev.map((item) =>
                              item.id === r.id
                                ? { ...item, broadcastError: err instanceof Error ? err.message : "Broadcast failed" }
                                : item
                            )
                          );
                        }
                      }}
                      style={{ padding: "0.25rem 0.65rem", borderRadius: 6, border: "1px solid #cbd5e1", background: "#f8fafc", cursor: "pointer", fontSize: "0.8rem" }}
                    >
                      Broadcast via Freighter
                    </button>
                  </div>
                </div>
                <p style={{ margin: "0.3rem 0", fontSize: "0.9rem" }}>{r.summary}</p>
                {r.explorerUrl && (
                  <p style={{ margin: "0.25rem 0", fontSize: "0.82rem" }}>
                    Submitted:{" "}
                    <a href={r.explorerUrl} target="_blank" rel="noreferrer" style={{ color: "#0369a1" }}>
                      {r.txHash}
                    </a>
                  </p>
                )}
                {r.broadcastError && (
                  <p style={{ margin: "0.25rem 0", fontSize: "0.82rem", color: "#b91c1c" }}>{r.broadcastError}</p>
                )}
                <pre style={{ margin: 0, fontSize: "0.78rem", background: "#f8fafc", padding: "0.5rem", borderRadius: 6, overflowX: "auto" }}>
                  {JSON.stringify(r.callSpec, null, 2)}
                </pre>
              </div>
            ))
          )}
        </section>
      )}
    </main>
  );
}
