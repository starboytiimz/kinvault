import assert from "node:assert/strict";
import test from "node:test";
import { Keypair, Networks } from "@stellar/stellar-sdk";
import { connectFreighterWallet, signTransactionWithFreighter } from "./wallet.ts";

const address = Keypair.random().publicKey();
const wallet = {
  isConnected: async () => ({ isConnected: true }),
  getNetwork: async () => ({ network: "TESTNET", networkPassphrase: Networks.TESTNET }),
  requestAccess: async () => ({ address }),
  getAddress: async () => ({ address }),
  signTransaction: async (xdr, options) => {
    assert.equal(xdr, "prepared");
    assert.deepEqual(options, { address, networkPassphrase: Networks.TESTNET });
    return { signedTxXdr: "signed", signerAddress: address };
  },
};

test("passes the configured network and selected account to the wallet SDK", async () => {
  assert.deepEqual(await connectFreighterWallet(Networks.TESTNET, wallet), { publicKey: address, network: "TESTNET" });
  assert.equal(await signTransactionWithFreighter("prepared", Networks.TESTNET, address, wallet), "signed");
});

test("refuses a missing wallet, wrong network, account switch and wrong signer", async () => {
  await assert.rejects(connectFreighterWallet(Networks.TESTNET, { ...wallet, isConnected: async () => ({ isConnected: false }) }), /not detected/);
  await assert.rejects(connectFreighterWallet(Networks.PUBLIC, wallet), /Switch Freighter/);
  await assert.rejects(signTransactionWithFreighter("prepared", Networks.TESTNET, "other", wallet), /account changed/);
  await assert.rejects(signTransactionWithFreighter("prepared", Networks.TESTNET, address, {
    ...wallet, signTransaction: async () => ({ signedTxXdr: "signed", signerAddress: "other" }),
  }), /expected account/);
});
