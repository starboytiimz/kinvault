"use client";

import React from "react";
import { WalletSession } from "../lib/wallet";

interface WalletConnectBarProps {
  session: WalletSession | null;
  roleLabel: string;
  error: string | null;
  busy: boolean;
  onConnect: () => void;
  onDisconnect: () => void;
}

export function WalletConnectBar({
  session,
  roleLabel,
  error,
  busy,
  onConnect,
  onDisconnect,
}: WalletConnectBarProps) {
  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        flexWrap: "wrap",
        gap: "0.75rem",
        padding: "0.75rem 1rem",
        marginBottom: "1rem",
        borderRadius: 10,
        background: "#fff",
        border: "1px solid #e2e8f0",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: "0.75rem", flexWrap: "wrap" }}>
        {session ? (
          <>
            <span style={{ fontWeight: 600, fontSize: "0.9rem" }}>
              Wallet: <code>{session.publicKey.slice(0, 8)}...{session.publicKey.slice(-6)}</code>
            </span>
            <span
              style={{
                fontSize: "0.78rem",
                padding: "0.15rem 0.5rem",
                borderRadius: 99,
                background: "#e0f2fe",
                color: "#0369a1",
                fontWeight: 600,
              }}
            >
              {session.network}
            </span>
            <span
              style={{
                fontSize: "0.78rem",
                padding: "0.15rem 0.5rem",
                borderRadius: 99,
                background: "#f1f5f9",
                color: "#334155",
                fontWeight: 600,
              }}
            >
              {roleLabel}
            </span>
          </>
        ) : (
          <span style={{ color: "#475569", fontSize: "0.9rem" }}>
            No Freighter wallet connected. Connect an admin or member Testnet wallet to interact with the contract.
          </span>
        )}
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
        {session ? (
          <button
            type="button"
            disabled={busy}
            onClick={onDisconnect}
            style={{
              padding: "0.45rem 0.9rem",
              borderRadius: 8,
              border: "1px solid #cbd5e1",
              background: "#f8fafc",
              cursor: busy ? "not-allowed" : "pointer",
              fontWeight: 600,
            }}
          >
            Disconnect
          </button>
        ) : (
          <button
            type="button"
            disabled={busy}
            onClick={onConnect}
            style={{
              padding: "0.45rem 0.9rem",
              borderRadius: 8,
              border: "none",
              background: "#0f172a",
              color: "#fff",
              cursor: busy ? "not-allowed" : "pointer",
              fontWeight: 600,
            }}
          >
            Connect Freighter
          </button>
        )}
      </div>
      {error && (
        <div role="alert" style={{ width: "100%", color: "#b91c1c", fontSize: "0.85rem" }}>
          {error}
        </div>
      )}
    </div>
  );
}
