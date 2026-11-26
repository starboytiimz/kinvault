import React from "react";

export const metadata = {
  title: "KinVault — Soroban Family Allowance Vault",
  description: "Programmable family allowance and household USDC budget vault on Stellar Soroban",
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body style={{ margin: 0, background: "#f8fafc", color: "#0f172a" }}>{children}</body>
    </html>
  );
}
