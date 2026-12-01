export interface WalletSession {
  publicKey: string;
  network: "TESTNET" | "PUBLIC";
  connected: boolean;
}

export const SOROBAN_RPC_URLS = {
  TESTNET: "https://soroban-testnet.stellar.org",
  PUBLIC: "https://mainnet.sorobanrpc.com",
} as const;

interface FreighterWindowApi {
  requestAccess?: () => Promise<{ address?: string; error?: string } | string>;
  getAddress?: () => Promise<{ address?: string; error?: string }>;
  getPublicKey?: () => Promise<string>;
  signTransaction?: (
    xdr: string,
    opts: { networkPassphrase: string; address?: string }
  ) => Promise<{ signedTxXdr?: string; error?: string } | string>;
}

function getFreighterApi(): FreighterWindowApi {
  if (typeof window === "undefined") {
    throw new Error("Wallet connection is only available in a browser environment.");
  }
  const win = window as unknown as {
    freighterApi?: FreighterWindowApi;
    freighter?: FreighterWindowApi;
  };
  const api = win.freighterApi ?? win.freighter;
  if (!api) {
    throw new Error(
      "Freighter wallet extension not detected. Install Freighter and unlock a Stellar Testnet account."
    );
  }
  return api;
}

/**
 * Connect to the Freighter browser wallet, supporting both modern Freighter (requestAccess/getAddress)
 * and legacy getPublicKey() APIs.
 */
export async function connectFreighterWallet(
  network: "TESTNET" | "PUBLIC" = "TESTNET"
): Promise<WalletSession> {
  const api = getFreighterApi();

  if (api.requestAccess) {
    const res = await api.requestAccess();
    if (typeof res === "string" && res) {
      return { publicKey: res, network, connected: true };
    }
    if (res && typeof res === "object") {
      if (res.error) throw new Error(res.error);
      if (res.address) return { publicKey: res.address, network, connected: true };
    }
  }

  if (api.getAddress) {
    const res = await api.getAddress();
    if (res.error) throw new Error(res.error);
    if (res.address) return { publicKey: res.address, network, connected: true };
  }

  if (api.getPublicKey) {
    const publicKey = await api.getPublicKey();
    if (publicKey) return { publicKey, network, connected: true };
  }

  throw new Error("Freighter did not return a Stellar public key.");
}

export function getRpcUrl(network: "TESTNET" | "PUBLIC" = "TESTNET"): string {
  return SOROBAN_RPC_URLS[network];
}

/**
 * Request a TransactionEnvelope XDR signature from Freighter.
 */
export async function signTransactionWithFreighter(
  xdr: string,
  networkPassphrase: string,
  address?: string
): Promise<string> {
  const api = getFreighterApi();
  if (!api.signTransaction) {
    throw new Error("Freighter signTransaction API is unavailable.");
  }
  const res = await api.signTransaction(xdr, { networkPassphrase, address });
  if (typeof res === "string") {
    return res;
  }
  if (res && typeof res === "object") {
    if (res.error) throw new Error(res.error);
    if (res.signedTxXdr) return res.signedTxXdr;
  }
  throw new Error("Freighter returned an empty signed transaction.");
}
