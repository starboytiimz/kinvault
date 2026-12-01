"use client";

import React, { useState } from "react";
import {
  computeActivePeriodUsed,
  computeRemainingAllowance,
  formatUsdc,
  MemberAllowanceView,
} from "../lib/kinvault";

interface MemberWithdrawCardProps {
  member: MemberAllowanceView;
  connectedAddress: string | null;
  vaultFrozen: boolean;
  busy: boolean;
  onWithdraw: (memberAddress: string, amountUsdc: string) => Promise<void>;
}

export function MemberWithdrawCard({
  member,
  connectedAddress,
  vaultFrozen,
  busy,
  onWithdraw,
}: MemberWithdrawCardProps) {
  const [amountInput, setAmountInput] = useState("25");
  const nowUnix = Math.floor(Date.now() / 1000);
  const usedInPeriod = computeActivePeriodUsed(member, nowUnix);
  const remaining = computeRemainingAllowance(member, nowUnix);
  const totalBudget = member.capPerPeriodStroops + member.bonusBalanceStroops;
  const pct = totalBudget > 0n ? Number((remaining * 100n) / totalBudget) : 0;
  const isConnectedMember = connectedAddress === member.member;
  const nextResetIso = new Date((member.periodStartUnix + member.periodSeconds) * 1000).toLocaleString();

  return (
    <div
      style={{
        border: isConnectedMember ? "2px solid #0369a1" : "1px solid #e2e8f0",
        borderRadius: 10,
        padding: "1rem",
        background: "#fff",
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "0.5rem", marginBottom: "0.4rem", flexWrap: "wrap" }}>
        <div>
          <strong>{member.label}</strong>{" "}
          {isConnectedMember && (
            <span style={{ fontSize: "0.75rem", padding: "0.1rem 0.45rem", borderRadius: 99, background: "#e0f2fe", color: "#0369a1", fontWeight: 600 }}>
              Your Wallet
            </span>
          )}{" "}
          <span
            style={{
              fontSize: "0.75rem",
              padding: "0.1rem 0.45rem",
              borderRadius: 99,
              background: member.paused ? "#fee2e2" : "#dcfce7",
              color: member.paused ? "#b91c1c" : "#15803d",
              fontWeight: 600,
            }}
          >
            {member.paused ? "Paused" : "Active"}
          </span>
        </div>
        <span style={{ fontWeight: 700 }}>{formatUsdc(remaining)} remaining</span>
      </div>

      <div style={{ fontSize: "0.8rem", color: "#64748b", marginBottom: "0.5rem", wordBreak: "break-all" }}>
        Member: <code>{member.member}</code>
      </div>

      <div style={{ fontSize: "0.85rem", color: "#334155", marginBottom: "0.5rem", display: "flex", gap: "1rem", flexWrap: "wrap" }}>
        <span>Cap: {formatUsdc(member.capPerPeriodStroops)} / {Math.round(member.periodSeconds / 3600)}h</span>
        <span>Withdrawn this period: {formatUsdc(usedInPeriod)}</span>
        <span>Bonus: {formatUsdc(member.bonusBalanceStroops)}</span>
        <span>Resets: {nextResetIso}</span>
      </div>

      <div style={{ height: 8, background: "#e2e8f0", borderRadius: 99, overflow: "hidden", marginBottom: "0.75rem" }}>
        <div style={{ width: `${Math.min(100, Math.max(0, pct))}%`, height: "100%", background: member.paused || vaultFrozen ? "#94a3b8" : "#0369a1" }} />
      </div>

      <div style={{ display: "flex", gap: "0.5rem", alignItems: "center", flexWrap: "wrap" }}>
        <input
          type="text"
          inputMode="decimal"
          aria-label={`Withdraw USDC amount for ${member.label}`}
          value={amountInput}
          onChange={(e) => setAmountInput(e.target.value)}
          style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", width: 120 }}
        />
        <button
          type="button"
          disabled={busy || !isConnectedMember}
          onClick={() => onWithdraw(member.member, amountInput)}
          style={{
            padding: "0.45rem 0.9rem",
            borderRadius: 6,
            background: isConnectedMember ? "#0f172a" : "#94a3b8",
            color: "#fff",
            border: "none",
            cursor: busy || !isConnectedMember ? "not-allowed" : "pointer",
            fontWeight: 600,
          }}
        >
          {busy ? "Submitting..." : "Sign & Withdraw On-Chain"}
        </button>
        {!isConnectedMember && (
          <small style={{ color: "#64748b" }}>
            Connect this member&apos;s Freighter wallet to authorize withdrawals.
          </small>
        )}
      </div>
    </div>
  );
}
