"use client";

import React, { useEffect, useRef, useState } from "react";
import {
  availableMemberWithdrawal,
  formatTokenAmount,
  isValidContractId,
  isValidStellarPublicKey,
  MemberAllowanceView,
  parseTokenAmount,
  TokenDisplay,
  VaultSummaryView,
} from "../lib/kinvault";
import {
  buildAdminWithdrawCall,
  buildFreezeCall,
  buildFundCall,
  buildInitCall,
  buildReleaseBonusCall,
  buildRemoveMemberCall,
  buildSetMemberCall,
  buildSetMemberPausedCall,
  buildWithdrawCall,
  ContractCallSpec,
  FeePreview,
  fetchVaultStateRpc,
  fetchVaultTtlDiagnostics,
  refreshTransaction,
  SorobanNetworkConfig,
  submitContractCall,
  SubmitResult,
  TESTNET_CONFIG,
  VaultTtlDiagnostics,
} from "../lib/soroban";
import {
  hasBlockingPendingReceipt,
  loadReceipts,
  ReceiptRecord,
  reconcilePendingReceipts,
  saveReceipts,
} from "../lib/receipts";
import {
  connectFreighterWallet,
  signTransactionWithFreighter,
  WalletSession,
} from "../lib/wallet";
import { WalletConnectBar } from "../components/WalletConnectBar";
import { VaultStatsBanner } from "../components/VaultStatsBanner";
import { MemberWithdrawCard } from "../components/MemberWithdrawCard";

export default function KinVaultDashboard() {
  const [activeTab, setActiveTab] = useState<"parent" | "member" | "receipts">("parent");
  const [session, setSession] = useState<WalletSession | null>(null);
  const [walletError, setWalletError] = useState<string | null>(null);

  const [contractId, setContractId] = useState(TESTNET_CONFIG.contractId);
  const [tokenIdInput, setTokenIdInput] = useState(TESTNET_CONFIG.defaultTokenId ?? "");
  const [summary, setSummary] = useState<VaultSummaryView | null>(null);
  const [members, setMembers] = useState<MemberAllowanceView[]>([]);
  const [latestLedger, setLatestLedger] = useState<number | null>(null);
  const [ttlDiagnostics, setTtlDiagnostics] = useState<VaultTtlDiagnostics | null>(null);
  const [lastFeePreview, setLastFeePreview] = useState<FeePreview | null>(null);

  const [busy, setBusy] = useState(false);
  const actionInFlight = useRef(false);
  const [uninitialized, setUninitialized] = useState(false);
  const [token, setToken] = useState<TokenDisplay | null>(null);
  const [statusBanner, setStatusBanner] = useState<{ tone: "info" | "ok" | "error"; text: string } | null>(null);
  const [receipts, setReceipts] = useState<ReceiptRecord[]>([]);
  const receiptsHydrated = useRef(false);

  const [fundInput, setFundInput] = useState("100");
  const [adminWithdrawInput, setAdminWithdrawInput] = useState("10");
  const [newAddr, setNewAddr] = useState("");
  const [newLabel, setNewLabel] = useState("Groceries");
  const [newCap, setNewCap] = useState("50");
  const [newPeriodHours, setNewPeriodHours] = useState("168");
  const [bonusInputs, setBonusInputs] = useState<Record<string, string>>({});

  const activeConfig: SorobanNetworkConfig = {
    rpcUrl: TESTNET_CONFIG.rpcUrl,
    networkPassphrase: TESTNET_CONFIG.networkPassphrase,
    contractId: contractId.trim(),
    defaultTokenId: tokenIdInput.trim(),
  };

  const hasPending = hasBlockingPendingReceipt(
    receipts,
    activeConfig.contractId,
    session?.publicKey
  );
  const writable = Boolean(session && summary && token && summary.totalBonusWithdrawnStroops !== null && !hasPending);
  const isAdmin = Boolean(writable && session?.publicKey === summary?.admin);

  useEffect(() => {
    const stored = loadReceipts(typeof window !== "undefined" ? window.localStorage : null);
    receiptsHydrated.current = true;
    if (stored.length === 0) return;
    setReceipts(stored);
    if (stored.some((item) => item.result.status === "PENDING")) {
      void reconcilePendingReceipts(
        TESTNET_CONFIG,
        stored,
        typeof window !== "undefined" ? window.localStorage : null
      ).then(({ receipts: reconciled, changed }) => {
        if (changed) setReceipts(reconciled);
      });
    }
  }, []);

  useEffect(() => {
    if (!receiptsHydrated.current) return;
    saveReceipts(typeof window !== "undefined" ? window.localStorage : null, receipts);
  }, [receipts]);

  async function runAction<T>(action: () => Promise<T>) {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy(true);
    try {
      return await action();
    } finally {
      actionInFlight.current = false;
      setBusy(false);
    }
  }

  function clearVaultState() {
    setSummary(null);
    setMembers([]);
    setToken(null);
    setLatestLedger(null);
    setTtlDiagnostics(null);
    setUninitialized(false);
  }

  async function syncOnChain(source: string, receipt?: string, minimumLedger = 0) {
    const res = await fetchVaultStateRpc(activeConfig, source, minimumLedger);
    if (res.live) {
      setSummary(res.summary);
      setMembers(res.members);
      setToken(res.token);
      setLatestLedger(res.latestLedger);
      setUninitialized(false);
      setTokenIdInput(res.summary.token);
      void fetchVaultTtlDiagnostics(
        activeConfig,
        res.members.map((m) => m.member)
      )
        .then(setTtlDiagnostics)
        .catch(() => setTtlDiagnostics(null));
      const status = res.summary.totalBonusWithdrawnStroops === null
        ? "This deployment uses an older contract. Use a Stage 1 or newer deployment to submit transactions."
        : `Synced at ledger #${res.latestLedger}.`;
      setStatusBanner({ tone: "ok", text: receipt ? `${receipt} ${status}` : status });
    } else {
      clearVaultState();
      setUninitialized(Boolean(res.uninitialized));
      setStatusBanner({ tone: "error", text: receipt ? `${receipt} Sync failed: ${res.reason}` : res.reason });
    }
  }

  function display(amount: bigint) {
    if (!token) throw new Error("Sync the vault to load its token information.");
    return formatTokenAmount(amount, token);
  }

  function parseAmount(input: string) {
    if (!token) throw new Error("Sync the vault to load its token information.");
    return parseTokenAmount(input, token.decimals);
  }

  function showReceipt(label: string, result: SubmitResult) {
    if (result.status === "CONFIRMED") {
      setStatusBanner({ tone: "ok", text: `${label} confirmed on ledger #${result.ledger}.` });
    } else {
      setStatusBanner({
        tone: result.status === "PENDING" ? "info" : "error",
        text: result.error ?? `${label} ${result.status.toLowerCase()}.`,
      });
    }
  }

  async function executeContractCall(actionLabel: string, spec: ContractCallSpec) {
    if (!session || spec.sourceAccount !== session.publicKey || hasPending) return;
    if (spec.method === "init" ? !uninitialized : !writable) return;
    return runAction(async () => {
      setStatusBanner({ tone: "info", text: "Simulating transaction and estimating Soroban resource fee..." });
      const result = await submitContractCall(
        activeConfig,
        spec,
        signTransactionWithFreighter,
        undefined,
        (preview) => {
          setLastFeePreview(preview);
          setStatusBanner({
            tone: "info",
            text: `Simulated at ledger ${preview.latestLedger}: resource fee ${preview.minResourceFeeStroops.toString()} stroops, max envelope fee ${preview.maxEnvelopeFeeStroops.toString()} stroops. Confirm in Freighter.`,
          });
        }
      );
      const item: ReceiptRecord = {
        id: crypto.randomUUID(),
        action: spec.method,
        summary: actionLabel,
        callSpec: spec,
        timestamp: new Date().toLocaleTimeString(),
        result,
      };
      setReceipts((previous) => [item, ...previous]);
      showReceipt(actionLabel, result);
      if (result.status === "CONFIRMED") {
        await syncOnChain(spec.sourceAccount, `${actionLabel} confirmed.`, result.ledger);
      }
      return result;
    });
  }

  async function handleRefreshReceipt(item: ReceiptRecord) {
    await runAction(async () => {
      const result = await refreshTransaction(activeConfig, item.result);
      setReceipts((previous) => previous.map((receipt) =>
        receipt.id === item.id ? { ...receipt, result } : receipt
      ));
      showReceipt(item.summary, result);
      if (result.status === "CONFIRMED" && session && item.callSpec.contractId === activeConfig.contractId) {
        await syncOnChain(session.publicKey, `${item.summary} confirmed.`, result.ledger);
      }
    });
  }

  async function handleConnectWallet() {
    await runAction(async () => {
      setWalletError(null);
      try {
        const next = await connectFreighterWallet(activeConfig.networkPassphrase);
        setSession(next);
        if (isValidContractId(contractId)) await syncOnChain(next.publicKey);
      } catch (err) {
        setWalletError(err instanceof Error ? err.message : "Failed to connect Freighter.");
      }
    });
  }

  function handleDisconnectWallet() {
    setSession(null);
    setWalletError(null);
    clearVaultState();
    setStatusBanner(null);
  }

  async function handleInitVault(e: React.FormEvent) {
    e.preventDefault();
    if (!session) {
      setStatusBanner({ tone: "error", text: "Connect the administrator Freighter wallet first." });
      return;
    }
    if (!isValidContractId(tokenIdInput)) {
      setStatusBanner({ tone: "error", text: "Enter a valid SEP-41 token contract ID (C...)." });
      return;
    }
    const spec = buildInitCall(activeConfig.contractId, session.publicKey, tokenIdInput.trim());
    await executeContractCall(`Initialize vault with token ${tokenIdInput.trim().slice(0, 8)}...`, spec);
  }

  async function handleFundVault(e: React.FormEvent) {
    e.preventDefault();
    if (!session) {
      setStatusBanner({ tone: "error", text: "Connect a funded Freighter wallet first." });
      return;
    }
    try {
      const stroops = parseAmount(fundInput);
      const spec = buildFundCall(activeConfig.contractId, session.publicKey, stroops);
      await executeContractCall(`Fund vault with ${display(stroops)}`, spec);
    } catch (err) {
      setStatusBanner({ tone: "error", text: err instanceof Error ? err.message : "Invalid fund amount." });
    }
  }

  async function handleAddMember(e: React.FormEvent) {
    e.preventDefault();
    if (!isAdmin || !session) {
      setStatusBanner({ tone: "error", text: "Connect the administrator Freighter wallet first." });
      return;
    }
    const memberAddr = newAddr.trim();
    if (!isValidStellarPublicKey(memberAddr)) {
      setStatusBanner({ tone: "error", text: "Enter a valid Stellar member public key (G...)." });
      return;
    }
    try {
      const capStroops = parseAmount(newCap);
      if (!/^\d+$/.test(newPeriodHours.trim())) {
        throw new Error("Enter a whole number of hours.");
      }
      const hours = BigInt(newPeriodHours.trim());
      const periodSeconds = hours * 3600n;
      const spec = buildSetMemberCall(
        activeConfig.contractId,
        session.publicKey,
        memberAddr,
        newLabel.trim() || "Member",
        capStroops,
        periodSeconds
      );
      const result = await executeContractCall(
        `Configure ${newLabel.trim() || "Member"} (${display(capStroops)} / ${hours}h)`,
        spec
      );
      if (result?.status === "CONFIRMED") setNewAddr("");
    } catch (err) {
      setStatusBanner({ tone: "error", text: err instanceof Error ? err.message : "Invalid member configuration." });
    }
  }

  async function handleToggleFreeze() {
    if (!isAdmin || !session || !summary) return;
    const next = !summary.frozen;
    const spec = buildFreezeCall(activeConfig.contractId, session.publicKey, next);
    await executeContractCall(next ? "Freeze vault" : "Unfreeze vault", spec);
  }

  async function handleToggleMemberPause(member: MemberAllowanceView) {
    if (!isAdmin || !session) return;
    const next = !member.paused;
    const spec = buildSetMemberPausedCall(activeConfig.contractId, session.publicKey, member.member, next);
    await executeContractCall(
      `${next ? "Pause" : "Unpause"} ${member.label}`,
      spec
    );
  }

  async function handleReleaseBonus(member: MemberAllowanceView) {
    if (!isAdmin || !session) return;
    try {
      const raw = bonusInputs[member.member] ?? "10";
      const stroops = parseAmount(raw);
      const spec = buildReleaseBonusCall(activeConfig.contractId, session.publicKey, member.member, stroops);
      await executeContractCall(`Release ${display(stroops)} bonus to ${member.label}`, spec);
    } catch (err) {
      setStatusBanner({ tone: "error", text: err instanceof Error ? err.message : "Invalid bonus amount." });
    }
  }

  async function handleRemoveMember(member: MemberAllowanceView) {
    if (!isAdmin || !session) return;
    const spec = buildRemoveMemberCall(activeConfig.contractId, session.publicKey, member.member);
    await executeContractCall(`Remove member ${member.label}`, spec);
  }

  async function handleAdminWithdraw(e: React.FormEvent) {
    e.preventDefault();
    if (!isAdmin || !session) return;
    try {
      const stroops = parseAmount(adminWithdrawInput);
      const spec = buildAdminWithdrawCall(activeConfig.contractId, session.publicKey, stroops);
      await executeContractCall(`Admin withdraw ${display(stroops)} unreserved`, spec);
    } catch (err) {
      setStatusBanner({ tone: "error", text: err instanceof Error ? err.message : "Invalid admin withdraw amount." });
    }
  }

  async function handleMemberWithdraw(memberAddress: string, amountInput: string) {
    if (!session) {
      setStatusBanner({ tone: "error", text: "Connect the member's Freighter wallet first." });
      return;
    }
    try {
      const stroops = parseAmount(amountInput);
      const member = members.find((candidate) => candidate.member === session.publicKey);
      if (!writable || !member || memberAddress !== member.member || !summary) return;
      if (stroops > availableMemberWithdrawal(member, summary)) {
        throw new Error("The amount exceeds the withdrawal available at the last sync.");
      }
      const spec = buildWithdrawCall(activeConfig.contractId, session.publicKey, stroops);
      await executeContractCall(`Member withdraw ${display(stroops)}`, spec);
    } catch (err) {
      setStatusBanner({ tone: "error", text: err instanceof Error ? err.message : "Invalid withdraw amount." });
    }
  }

  const roleLabel = !session
    ? "Disconnected"
    : summary && session.publicKey === summary.admin
    ? "Vault Admin"
    : members.some((m) => m.member === session.publicKey)
    ? "Household Member"
    : "Connected Account";

  return (
    <main style={{ maxWidth: 960, margin: "2rem auto", fontFamily: "system-ui, sans-serif", padding: "0 1rem" }}>
      <header style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: "1rem", marginBottom: "1rem", flexWrap: "wrap" }}>
        <div>
          <h1 style={{ margin: 0 }}>KinVault</h1>
          <p style={{ margin: "0.25rem 0 0", color: "#475569" }}>
            Household allowance vault on Stellar
          </p>
        </div>
        <div style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap" }}>
          <button
            type="button"
            disabled={busy || !session}
            aria-label="Sync on-chain vault summary from Soroban RPC"
            onClick={() => { if (session) void runAction(() => syncOnChain(session.publicKey)); }}
            style={{
              padding: "0.55rem 0.9rem",
              borderRadius: 8,
              border: "1px solid #cbd5e1",
              background: "#fff",
              color: "#0f172a",
              cursor: busy ? "not-allowed" : "pointer",
              fontWeight: 600,
            }}
          >
            {busy ? "Syncing..." : "Sync On-Chain State"}
          </button>
          {summary && isAdmin && (
            <button
              type="button"
              disabled={busy}
              onClick={handleToggleFreeze}
              style={{
                padding: "0.55rem 1rem",
                borderRadius: 8,
                border: "none",
                background: summary.frozen ? "#b91c1c" : "#0f172a",
                color: "#fff",
                cursor: busy ? "not-allowed" : "pointer",
                fontWeight: 600,
              }}
            >
              {summary.frozen ? "Unfreeze Vault" : "Emergency Freeze"}
            </button>
          )}
        </div>
      </header>

      <section
        aria-label="Network and contract configuration"
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 260px), 1fr))",
          gap: "0.75rem",
          padding: "0.85rem 1rem",
          marginBottom: "1rem",
          borderRadius: 10,
          background: "#fff",
          border: "1px solid #e2e8f0",
        }}
      >
        <div>
          <label htmlFor="contract-id-input" style={{ display: "block", fontSize: "0.78rem", color: "#64748b", marginBottom: 4 }}>
            KinVault Contract ID (C...)
          </label>
          <input
            id="contract-id-input"
            type="text"
            placeholder="C... (deployed KinVault contract)"
            value={contractId}
            disabled={busy}
            onChange={(e) => {
              setContractId(e.target.value);
              setTokenIdInput(TESTNET_CONFIG.defaultTokenId ?? "");
              clearVaultState();
              setStatusBanner(null);
            }}
            style={{ width: "100%", boxSizing: "border-box", padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", fontFamily: "monospace", fontSize: "0.82rem" }}
          />
        </div>
        <div>
          <label htmlFor="token-id-input" style={{ display: "block", fontSize: "0.78rem", color: "#64748b", marginBottom: 4 }}>
            SEP-41 Token Contract ID (C...)
          </label>
          <input
            id="token-id-input"
            type="text"
            placeholder="C... (Testnet XLM SAC or SEP-41 token)"
            value={tokenIdInput}
            disabled={busy || Boolean(summary)}
            onChange={(e) => setTokenIdInput(e.target.value)}
            style={{ width: "100%", boxSizing: "border-box", padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", fontFamily: "monospace", fontSize: "0.82rem" }}
          />
        </div>
        <div style={{ fontSize: "0.8rem", color: "#475569", alignSelf: "center" }}>
          <div><strong>RPC:</strong> {activeConfig.rpcUrl}</div>
          <div><strong>Admin:</strong> {summary ? <code>{summary.admin.slice(0, 10)}...</code> : "Not synced"}</div>
        </div>
      </section>

      <WalletConnectBar
        session={session}
        roleLabel={roleLabel}
        error={walletError}
        busy={busy}
        onConnect={handleConnectWallet}
        onDisconnect={handleDisconnectWallet}
      />

      <VaultStatsBanner summary={summary} latestLedger={latestLedger} token={token} />

      {ttlDiagnostics && (
        <section
          aria-label="Storage TTL diagnostics"
          style={{
            padding: "0.7rem 1rem",
            marginBottom: "1rem",
            borderRadius: 8,
            background: ttlDiagnostics.needsAttention ? "#fffbeb" : "#f8fafc",
            border: `1px solid ${ttlDiagnostics.needsAttention ? "#f59e0b" : "#e2e8f0"}`,
            fontSize: "0.82rem",
            color: "#334155",
          }}
        >
          <strong>Storage TTL (ledger {ttlDiagnostics.latestLedger}):</strong>{" "}
          Vault instance {ttlDiagnostics.instance.status} ({ttlDiagnostics.instance.guidance})
          {ttlDiagnostics.members.length > 0 && (
            <div style={{ marginTop: 4 }}>
              Members:{" "}
              {ttlDiagnostics.members
                .map((m) => `${m.label} ${m.status} (${m.remainingLedgers} ledgers)`)
                .join(" · ")}
            </div>
          )}
          {lastFeePreview && (
            <div style={{ marginTop: 4, color: "#475569" }}>
              Last simulated fee ({lastFeePreview.method}): {lastFeePreview.minResourceFeeStroops.toString()} resource stroops / {lastFeePreview.maxEnvelopeFeeStroops.toString()} max envelope stroops.
            </div>
          )}
        </section>
      )}

      {statusBanner && (
        <div
          role={statusBanner.tone === "error" ? "alert" : "status"}
          aria-live="polite"
          style={{
            padding: "0.7rem 1rem",
            marginBottom: "1rem",
            borderRadius: 8,
            background:
              statusBanner.tone === "error"
                ? "#fef2f2"
                : statusBanner.tone === "ok"
                ? "#f0fdf4"
                : "#f1f5f9",
            border: `1px solid ${
              statusBanner.tone === "error"
                ? "#fecaca"
                : statusBanner.tone === "ok"
                ? "#bbf7d0"
                : "#cbd5e1"
            }`,
            color:
              statusBanner.tone === "error"
                ? "#991b1b"
                : statusBanner.tone === "ok"
                ? "#166534"
                : "#0f172a",
            fontSize: "0.9rem",
          }}
        >
          {statusBanner.text}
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
              ? "Admin Vault Manager"
              : tab === "member"
              ? "Member Withdraw Portal"
              : `On-Chain Receipts (${receipts.length})`}
          </button>
        ))}
      </nav>

      {activeTab === "parent" && (
        <section style={{ display: "grid", gap: "1rem" }}>
          {uninitialized && (
            <form
              onSubmit={handleInitVault}
              style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem", background: "#fff" }}
            >
              <h2 style={{ marginTop: 0, fontSize: "1.05rem" }}>Initialize vault</h2>
              <p style={{ margin: "0 0 0.75rem", fontSize: "0.85rem", color: "#475569" }}>
                If this contract has not been initialized yet, connect the administrator wallet and call <code>init(admin, token)</code>.
              </p>
              <button
                type="submit"
                disabled={busy || !session || hasPending}
                style={{ padding: "0.45rem 1rem", borderRadius: 6, background: "#0f172a", color: "#fff", border: "none", cursor: busy || !session || hasPending ? "not-allowed" : "pointer", fontWeight: 600 }}
              >
                Initialize Vault On-Chain
              </button>
            </form>
          )}

          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 280px), 1fr))", gap: "1rem" }}>
            <form
              onSubmit={handleFundVault}
              style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem", background: "#fff" }}
            >
              <h2 style={{ marginTop: 0, fontSize: "1.05rem" }}>Fund Vault (SEP-41 Token)</h2>
              <div style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap" }}>
                <input
                  type="text"
                  inputMode="decimal"
                  aria-label="Fund amount in token units"
                  value={fundInput}
                  onChange={(e) => setFundInput(e.target.value)}
                  style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", width: 120 }}
                />
                <button
                  type="submit"
                  disabled={busy || !writable}
                  style={{ padding: "0.45rem 1rem", borderRadius: 6, background: "#0369a1", color: "#fff", border: "none", cursor: busy || !writable ? "not-allowed" : "pointer", fontWeight: 600 }}
                >
                  Deposit On-Chain
                </button>
              </div>
            </form>

            <form
              onSubmit={handleAdminWithdraw}
              style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem", background: "#fff" }}
            >
              <h2 style={{ marginTop: 0, fontSize: "1.05rem" }}>Admin Reclaim Unreserved Funds</h2>
              <div style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap" }}>
                <input
                  type="text"
                  inputMode="decimal"
                  aria-label="Admin reclaim amount"
                  value={adminWithdrawInput}
                  onChange={(e) => setAdminWithdrawInput(e.target.value)}
                  style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", width: 120 }}
                />
                <button
                  type="submit"
                  disabled={busy || !isAdmin}
                  style={{ padding: "0.45rem 1rem", borderRadius: 6, background: "#334155", color: "#fff", border: "none", cursor: busy || !isAdmin ? "not-allowed" : "pointer", fontWeight: 600 }}
                >
                  Reclaim Unreserved
                </button>
              </div>
            </form>
          </div>

          <form
            onSubmit={handleAddMember}
            style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem", background: "#fff", display: "grid", gap: "0.6rem" }}
          >
            <h2 style={{ margin: 0, fontSize: "1.05rem" }}>Configure Household Member Allowance</h2>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 130px), 1fr))", gap: "0.5rem" }}>
              <input
                placeholder="Member Stellar G... Public Key"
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
                type="text"
                inputMode="decimal"
                placeholder="Cap"
                value={newCap}
                onChange={(e) => setNewCap(e.target.value)}
                style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1" }}
              />
              <input
                type="number"
                min={1}
                placeholder="Period (hours)"
                value={newPeriodHours}
                onChange={(e) => setNewPeriodHours(e.target.value)}
                style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1" }}
              />
            </div>
            <div>
              <button
                type="submit"
                disabled={busy || !isAdmin}
                style={{ padding: "0.45rem 1rem", borderRadius: 6, background: "#0f172a", color: "#fff", border: "none", cursor: busy || !isAdmin ? "not-allowed" : "pointer", fontWeight: 600 }}
              >
                Save Member On-Chain
              </button>
            </div>
          </form>

          <div style={{ display: "grid", gap: "0.75rem" }}>
            {members.length === 0 ? (
              <p style={{ color: "#64748b" }}>
                No active members loaded. Sync an initialized vault contract or configure a member above.
              </p>
            ) : (
              members.map((m) => {
                return (
                  <div
                    key={m.member}
                    style={{
                      border: "1px solid #e2e8f0",
                      borderRadius: 10,
                      padding: "0.9rem 1rem",
                      background: "#fff",
                      display: "grid",
                      gap: "0.5rem",
                    }}
                  >
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: "0.5rem" }}>
                      <div>
                        <strong>{m.label}</strong>{" "}
                        <span
                          style={{
                            fontSize: "0.75rem",
                            padding: "0.1rem 0.45rem",
                            borderRadius: 99,
                            background: m.paused ? "#fee2e2" : "#dcfce7",
                            color: m.paused ? "#b91c1c" : "#15803d",
                            fontWeight: 600,
                          }}
                        >
                          {m.paused ? "Paused" : "Active"}
                        </span>
                        <div style={{ fontSize: "0.78rem", color: "#64748b", wordBreak: "break-all" }}>
                          <code>{m.member}</code>
                        </div>
                        <div style={{ fontSize: "0.85rem", color: "#334155", marginTop: 4 }}>
                          Cap: {display(m.capPerPeriodStroops)} / {m.periodSeconds.toString()}s · Bonus: {display(m.bonusBalanceStroops)} · Allowance and bonus remaining: <strong>{display(m.remainingAllowanceStroops)}</strong>
                        </div>
                      </div>
                      <div style={{ display: "flex", gap: "0.4rem", alignItems: "center", flexWrap: "wrap" }}>
                        <input
                          type="text"
                          inputMode="decimal"
                          aria-label={`Bonus amount for ${m.label}`}
                          value={bonusInputs[m.member] ?? "10"}
                          onChange={(e) => setBonusInputs((prev) => ({ ...prev, [m.member]: e.target.value }))}
                          style={{ padding: "0.35rem", borderRadius: 6, border: "1px solid #cbd5e1", width: 70 }}
                        />
                        <button
                          type="button"
                          disabled={busy || !isAdmin}
                          onClick={() => handleReleaseBonus(m)}
                          style={{ padding: "0.35rem 0.7rem", borderRadius: 6, border: "1px solid #cbd5e1", background: "#f8fafc", cursor: busy || !isAdmin ? "not-allowed" : "pointer" }}
                        >
                          +Bonus
                        </button>
                        <button
                          type="button"
                          disabled={busy || !isAdmin}
                          onClick={() => handleToggleMemberPause(m)}
                          style={{ padding: "0.35rem 0.7rem", borderRadius: 6, border: "1px solid #cbd5e1", background: m.paused ? "#dcfce7" : "#fef3c7", cursor: busy || !isAdmin ? "not-allowed" : "pointer" }}
                        >
                          {m.paused ? "Unpause" : "Pause"}
                        </button>
                        <button
                          type="button"
                          disabled={busy || !isAdmin}
                          onClick={() => handleRemoveMember(m)}
                          style={{ padding: "0.35rem 0.7rem", borderRadius: 6, border: "1px solid #fecaca", background: "#fef2f2", color: "#b91c1c", cursor: busy || !isAdmin ? "not-allowed" : "pointer" }}
                        >
                          Remove
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </section>
      )}

      {activeTab === "member" && (
        <section style={{ display: "grid", gap: "1rem" }}>
          {!summary || !token || members.length === 0 ? (
            <p style={{ color: "#64748b" }}>
              No active members synced from Soroban. Connect a wallet and click &quot;Sync On-Chain State&quot;.
            </p>
          ) : (
            members.map((m) => (
              <MemberWithdrawCard
                key={m.member}
                member={m}
                connectedAddress={session?.publicKey ?? null}
                summary={summary}
                token={token}
                enabled={writable}
                busy={busy}
                onWithdraw={handleMemberWithdraw}
              />
            ))
          )}
        </section>
      )}

      {activeTab === "receipts" && (
        <section style={{ display: "grid", gap: "0.75rem" }}>
          {receipts.length === 0 ? (
            <p style={{ color: "#64748b" }}>
              No transactions submitted in this session yet. Actions from Admin or Member tabs sign and submit directly to Soroban RPC.
            </p>
          ) : (
            receipts.map((r) => (
              <div key={r.id} style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "0.85rem 1rem", background: "#fff" }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "0.5rem" }}>
                  <div>
                    <strong>{r.action}()</strong>{" "}
                    <span
                      style={{
                        fontSize: "0.75rem",
                        padding: "0.1rem 0.45rem",
                        borderRadius: 99,
                        background: r.result.status === "CONFIRMED" ? "#dcfce7" : r.result.status === "PENDING" ? "#fef3c7" : "#fee2e2",
                        color: r.result.status === "CONFIRMED" ? "#15803d" : r.result.status === "PENDING" ? "#854d0e" : "#b91c1c",
                        fontWeight: 600,
                      }}
                    >
                      {r.result.status}
                    </span>
                  </div>
                  <small style={{ color: "#64748b" }}>{r.timestamp}</small>
                </div>
                <p style={{ margin: "0.3rem 0", fontSize: "0.9rem" }}>{r.summary}</p>
                {r.result.explorerUrl && r.result.txHash && (
                  <p style={{ margin: "0.25rem 0", fontSize: "0.82rem" }}>
                    Tx:{" "}
                    <a href={r.result.explorerUrl} target="_blank" rel="noreferrer" style={{ color: "#0369a1", overflowWrap: "anywhere" }}>
                      {r.result.txHash}
                    </a>
                  </p>
                )}
                {r.result.error && (
                  <p style={{ margin: "0.25rem 0", fontSize: "0.85rem", color: "#b91c1c" }}>
                    {r.result.error}
                  </p>
                )}
                {r.result.status === "PENDING" && (
                  <button type="button" disabled={busy} onClick={() => handleRefreshReceipt(r)}>
                    Check confirmation
                  </button>
                )}
                <pre style={{ margin: 0, fontSize: "0.76rem", background: "#f8fafc", padding: "0.5rem", borderRadius: 6, overflowX: "auto" }}>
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
