"use client";

import React from "react";
import { formatUsdc, VaultSummaryView } from "../lib/kinvault";

export function VaultStatsBanner({
  summary,
  latestLedger,
}: {
  summary: VaultSummaryView | null;
  latestLedger: number | null;
}) {
  return (
    <section
      aria-label="On-chain vault summary"
      style={{
        display: "grid",
        gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))",
        gap: "0.75rem",
        marginBottom: "1rem",
      }}
    >
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>On-Chain Vault Balance</small>
        <div style={{ fontSize: "1.2rem", fontWeight: 700 }}>
          {summary ? formatUsdc(summary.currentBalanceStroops) : "Not synced"}
        </div>
      </div>
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>Reserved Bonuses</small>
        <div style={{ fontSize: "1.2rem", fontWeight: 700 }}>
          {summary ? formatUsdc(summary.totalReservedBonusesStroops) : "—"}
        </div>
      </div>
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>Admin Available</small>
        <div style={{ fontSize: "1.2rem", fontWeight: 700 }}>
          {summary ? formatUsdc(summary.availableForAdminWithdrawStroops) : "—"}
        </div>
      </div>
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>Active Members</small>
        <div style={{ fontSize: "1.2rem", fontWeight: 700 }}>
          {summary ? summary.memberCount : "—"}
        </div>
      </div>
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>
          Vault Status {latestLedger ? `(Ledger #${latestLedger})` : ""}
        </small>
        <div
          style={{
            fontSize: "1.2rem",
            fontWeight: 700,
            color: !summary ? "#64748b" : summary.frozen ? "#b91c1c" : "#15803d",
          }}
        >
          {!summary ? "Unsynced" : summary.frozen ? "Frozen" : "Active"}
        </div>
      </div>
    </section>
  );
}
