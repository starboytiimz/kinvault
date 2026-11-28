"use client";

import React from "react";
import { formatUsdc } from "../lib/kinvault";

export function VaultStatsBanner({
  balanceStroops,
  memberCount,
  frozen,
}: {
  balanceStroops: bigint;
  memberCount: number;
  frozen: boolean;
}) {
  return (
    <section
      style={{
        display: "grid",
        gridTemplateColumns: "repeat(3, 1fr)",
        gap: "0.75rem",
        marginBottom: "1rem",
      }}
    >
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>Vault Balance</small>
        <div style={{ fontSize: "1.25rem", fontWeight: 700 }}>{formatUsdc(balanceStroops)}</div>
      </div>
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>Family Members</small>
        <div style={{ fontSize: "1.25rem", fontWeight: 700 }}>{memberCount}</div>
      </div>
      <div style={{ padding: "0.75rem", borderRadius: 10, background: "#fff", border: "1px solid #e2e8f0" }}>
        <small style={{ color: "#64748b" }}>Vault Status</small>
        <div style={{ fontSize: "1.25rem", fontWeight: 700, color: frozen ? "#b91c1c" : "#15803d" }}>
          {frozen ? "Frozen" : "Active"}
        </div>
      </div>
    </section>
  );
}
