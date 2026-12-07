import React from "react";

export const metadata = {
  title: "KinVault | Soroban Pooled-Cap Discretionary Vault",
  description: "Pooled-cap discretionary spending and backed-bonus vault on Stellar Soroban",
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body style={{ margin: 0, background: "#f8fafc", color: "#0f172a" }}>{children}</body>
    </html>
  );
}
