import freighter from "@stellar/freighter-api";

export interface WalletSession {
  publicKey: string;
  network: string;
}


async function requireNetwork(networkPassphrase: string, wallet: typeof freighter) {
  const result = await wallet.getNetwork();
  if (result.error) throw new Error(result.error.message || "Freighter could not read its network.");
  if (result.networkPassphrase !== networkPassphrase) {
    throw new Error("Switch Freighter to the network configured for this vault.");
  }
  return result.network;
}

export async function connectFreighterWallet(
  networkPassphrase: string,
  wallet = freighter
): Promise<WalletSession> {
  const connection = await wallet.isConnected();
  if (!connection.isConnected) {
    throw new Error("Freighter extension not detected. Install and unlock it, then try again.");
  }
  const network = await requireNetwork(networkPassphrase, wallet);
  const access = await wallet.requestAccess();
  if (access.error) throw new Error(access.error.message || "Freighter access was declined.");
  if (!access.address) throw new Error("Freighter did not return an account address.");
  return { publicKey: access.address, network };
}

export async function signTransactionWithFreighter(
  xdr: string,
  networkPassphrase: string,
  address: string,
  wallet = freighter
): Promise<string> {
  await requireNetwork(networkPassphrase, wallet);
  const active = await wallet.getAddress();
  if (active.error || active.address !== address) {
    throw new Error("The active Freighter account changed. Reconnect the intended account.");
  }
  const result = await wallet.signTransaction(xdr, { networkPassphrase, address });
  if (result.error) throw new Error(result.error.message || "Freighter declined the signature.");
  if (!result.signedTxXdr || result.signerAddress !== address) {
    throw new Error("Freighter did not return a signature from the expected account.");
  }
  return result.signedTxXdr;
}
