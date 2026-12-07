"use client";

import React, { useState } from "react";
import {
  availableMemberWithdrawal,
  formatTokenAmount,
  TokenDisplay,
  VaultSummaryView,
  MemberAllowanceView,
} from "../lib/kinvault";

interface MemberWithdrawCardProps {
  member: MemberAllowanceView;
  connectedAddress: string | null;
  summary: VaultSummaryView;
  token: TokenDisplay;
  enabled: boolean;
  busy: boolean;
  onWithdraw: (memberAddress: string, amountInput: string) => Promise<void>;
}

export function MemberWithdrawCard({
  member,
  connectedAddress,
  summary,
  token,
  enabled,
  busy,
  onWithdraw,
}: MemberWithdrawCardProps) {
  const [amountInput, setAmountInput] = useState("25");
  const available = availableMemberWithdrawal(member, summary);
  const isConnectedMember = connectedAddress === member.member;
  const disabled = busy || !enabled || !isConnectedMember || available === 0n;
  const status = summary.frozen ? "Vault frozen" : member.paused ? "Paused" : "Active";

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
            {status}
          </span>
        </div>
        <span style={{ fontWeight: 700 }}>{formatTokenAmount(available, token)} available to withdraw</span>
      </div>

      <div style={{ fontSize: "0.8rem", color: "#64748b", marginBottom: "0.5rem", wordBreak: "break-all" }}>
        Member: <code>{member.member}</code>
      </div>

      <div style={{ fontSize: "0.85rem", color: "#334155", marginBottom: "0.5rem", display: "flex", gap: "1rem", flexWrap: "wrap" }}>
        <span>Cap: {formatTokenAmount(member.capPerPeriodStroops, token)} / {member.periodSeconds.toString()}s</span>
        <span>Allowance and bonus remaining: {formatTokenAmount(member.remainingAllowanceStroops, token)}</span>
        <span>Reserved bonus: {formatTokenAmount(member.bonusBalanceStroops, token)}</span>
      </div>

      <div style={{ display: "flex", gap: "0.5rem", alignItems: "center", flexWrap: "wrap" }}>
        <input
          type="text"
          inputMode="decimal"
          aria-label={`Withdraw token amount for ${member.label}`}
          value={amountInput}
          onChange={(e) => setAmountInput(e.target.value)}
          style={{ padding: "0.45rem", borderRadius: 6, border: "1px solid #cbd5e1", width: 120 }}
        />
        <button
          type="button"
          disabled={disabled}
          onClick={() => onWithdraw(member.member, amountInput)}
          style={{
            padding: "0.45rem 0.9rem",
            borderRadius: 6,
            background: isConnectedMember ? "#0f172a" : "#94a3b8",
            color: "#fff",
            border: "none",
            cursor: disabled ? "not-allowed" : "pointer",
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
