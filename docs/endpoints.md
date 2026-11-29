# Network endpoints

The addresses of each Keel network, in one place. Every example in these
docs is written with the names in the first column, so the same example
works on any network: set the values from the column of the network you
are on.

| Name | Testnet | Mainnet |
|---|---|---|
| Status | Live | Not launched |
| `KEEL_RPC`: the node RPC | `https://testnet.keelchain.com/rpc` | to be announced |
| `KEEL_API`: the read API | `https://testnet.keelchain.com/api` | to be announced |
| `KEEL_WS`: the WebSocket | `wss://testnet.keelchain.com/rpc/v1/ws` | to be announced |
| `KEEL_CHAIN_ID`: the chain id an action is signed for | `3` | to be announced |
| Explorer | [testnet.keelchain.com](https://testnet.keelchain.com/) | to be announced |
| Harbor, for exchanges | [harbor.keelchain.com](https://harbor.keelchain.com/) | the same site, with the network chosen in it |
| Faucet | [faucet.keelchain.com](https://faucet.keelchain.com/) | none: KEEL on mainnet is bought, earned or received |
| Coins are | test coins with no value | real |

In a shell, for the testnet:

```
export KEEL_RPC=https://testnet.keelchain.com/rpc
export KEEL_API=https://testnet.keelchain.com/api
export KEEL_WS=wss://testnet.keelchain.com/rpc/v1/ws
export KEEL_CHAIN_ID=3
```

A node you run yourself answers on `http://127.0.0.1:<rpc-port>`, and a
local devnet's chain id is 1.

An action is signed for one chain id, so an action signed for the testnet
is not valid on mainnet, and the other way round. Keys are the same on
every network: the same address exists on each, with separate balances.

What differs between the networks beyond their addresses (which external
networks they hold coins on, how often the testnet is reset, how a client
is registered) is in `testnet.md` and `networks.md`.
