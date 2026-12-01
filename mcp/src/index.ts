#!/usr/bin/env node
/**
 * V3 : serveur MCP praesia-lite.
 *
 * Fine couche d'adaptation : il expose 5 outils à un agent IA (Claude
 * Desktop) et relaie chaque appel à l'API Rust (`cargo run --bin server`).
 * AUCUNE règle métier ici : la validation des montants, les mandats, les
 * plafonds et le solde sont décidés côté Rust. Une seule source de vérité.
 *
 * Transport : stdio. Claude Desktop lance ce process et lui parle en JSON-RPC
 * sur stdin/stdout. Donc : ne jamais écrire sur stdout (console.log) ;
 * les logs vont sur stderr (console.error).
 */
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";

const API_URL = (process.env.PRAESIA_API_URL ?? "http://127.0.0.1:3000").replace(/\/$/, "");

const AMOUNT_HELP =
  'Montant en euros sous forme de texte, point décimal, 2 décimales max : "49.99", "50", "0.5". Pas de virgule ni de symbole €.';

// ---------------------------------------------------------------------------
// Appel HTTP vers l'API Rust
// ---------------------------------------------------------------------------

type ToolResult = { content: { type: "text"; text: string }[]; isError?: boolean };

async function callApi(method: "GET" | "POST", path: string, body?: unknown): Promise<ToolResult> {
  let response: Response;
  try {
    response = await fetch(`${API_URL}${path}`, {
      method,
      headers: body ? { "content-type": "application/json" } : undefined,
      body: body ? JSON.stringify(body) : undefined,
    });
  } catch {
    return error(
      `L'API praesia-lite ne répond pas sur ${API_URL}. ` +
        "Démarre-la dans un terminal avec `cargo run --bin server` depuis le dossier du projet.",
    );
  }

  const text = await response.text();
  let data: unknown = text;
  try {
    data = JSON.parse(text);
  } catch {
    /* réponse non JSON : on la renvoie telle quelle */
  }

  if (!response.ok) {
    const message =
      typeof data === "object" && data !== null && "message" in data ? String((data as { message: unknown }).message) : text;
    return error(`Erreur ${response.status} : ${message}`);
  }
  return { content: [{ type: "text", text: JSON.stringify(data, null, 2) }] };
}

function error(message: string): ToolResult {
  return { content: [{ type: "text", text: message }], isError: true };
}

// ---------------------------------------------------------------------------
// Outils
// ---------------------------------------------------------------------------

const server = new McpServer({ name: "praesia-lite", version: "0.1.0" });

server.registerTool(
  "create_account",
  {
    title: "Créer un compte",
    description: "Crée un compte en euros avec un solde initial. Échoue si l'identifiant existe déjà.",
    inputSchema: {
      id: z.string().min(1).describe('Identifiant du compte, ex. "acc-nicolas"'),
      initial_balance: z.string().describe(`Solde initial. ${AMOUNT_HELP}`),
    },
    annotations: { readOnlyHint: false, idempotentHint: false },
  },
  async ({ id, initial_balance }) => callApi("POST", "/accounts", { id, initial_balance }),
);

server.registerTool(
  "create_mandate",
  {
    title: "Créer un mandat",
    description:
      "Crée un mandat : sur ce compte, l'agent a le droit de payer CE destinataire jusqu'à max_per_payment euros PAR opération. " +
      "Sans mandat, tout paiement vers ce destinataire est refusé. Le nom du destinataire doit correspondre exactement (majuscules comprises).",
    inputSchema: {
      id: z.string().min(1).describe('Identifiant du mandat, ex. "mdt-amazon"'),
      account_id: z.string().min(1).describe("Compte sur lequel le mandat s'applique"),
      recipient: z.string().min(1).describe('Destinataire autorisé, ex. "Amazon", "Scierie Dupont"'),
      max_per_payment: z.string().describe(`Plafond par opération. ${AMOUNT_HELP}`),
    },
    annotations: { readOnlyHint: false, idempotentHint: false },
  },
  async (args) => callApi("POST", "/mandates", args),
);

server.registerTool(
  "request_payment",
  {
    title: "Demander un paiement",
    description:
      "Demande l'autorisation d'un paiement et, s'il est approuvé, débite immédiatement le compte. " +
      'La réponse contient status "approved" ou "declined" avec la raison (RecipientNotAllowed, AmountOverLimit, ' +
      "InsufficientFunds, InvalidAmount) et le solde après opération. " +
      "IMPORTANT : un refus est une décision définitive des règles fixées par l'humain. Ne réessaie jamais en modifiant " +
      "le montant, en découpant le paiement ou en changeant de destinataire pour contourner un refus : explique le refus " +
      "à l'utilisateur et laisse-le décider. Chaque appel approuvé débite de l'argent réel : ne le rappelle pas pour " +
      '"vérifier", utilise get_balance ou get_history.',
    inputSchema: {
      account_id: z.string().min(1).describe("Compte à débiter"),
      recipient: z.string().min(1).describe("Destinataire du paiement"),
      amount: z.string().describe(`Montant. ${AMOUNT_HELP}`),
      reason: z.string().min(1).describe('Motif du paiement, ex. "Planches de chêne pour la terrasse"'),
    },
    annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: false },
  },
  async (args) => callApi("POST", "/payments", args),
);

server.registerTool(
  "get_balance",
  {
    title: "Consulter le solde",
    description: "Renvoie le solde actuel d'un compte.",
    inputSchema: {
      account_id: z.string().min(1).describe("Identifiant du compte"),
    },
    annotations: { readOnlyHint: true },
  },
  async ({ account_id }) => callApi("GET", `/accounts/${encodeURIComponent(account_id)}/balance`),
);

server.registerTool(
  "get_history",
  {
    title: "Historique des décisions",
    description:
      "Renvoie l'historique de toutes les demandes de paiement évaluées, approuvées ET refusées, avec la raison. " +
      "Optionnellement filtré sur un compte.",
    inputSchema: {
      account_id: z.string().min(1).optional().describe("Filtrer sur ce compte (optionnel)"),
    },
    annotations: { readOnlyHint: true },
  },
  async ({ account_id }) =>
    callApi("GET", account_id ? `/history?account_id=${encodeURIComponent(account_id)}` : "/history"),
);

// ---------------------------------------------------------------------------

const transport = new StdioServerTransport();
await server.connect(transport);
console.error(`praesia-lite MCP prêt (API : ${API_URL})`);
