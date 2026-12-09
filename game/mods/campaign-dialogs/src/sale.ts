// The shops system's talk: a keeper sells in its own talk, the way the game's sellers do (Medigoron's knife, the bottle
// man, the bean seller), with no window of the campaign's. After the keeper's dialog has said its lines, the shop's
// greeting, then the game's question of up to four answers naming the offers (three a question; the fourth is "Something
// else", on to the next three, or "Nothing" on the last). Before the question, the game's
// `EventTriggerExcludeNextTalkChoice` hides an offer sold out or not on the shelf yet (a flag of the campaign's that the
// runtime keeps up, the shops submod: game/mods/campaign-shops/src/runtime.ts). An offer picked: the price set where the game's SimpleShop flow keeps it
// (`SimpleShop_Price`), the game's rupee display opened, and the two-way question of its price. Yes: the game's check of
// the purse (`EventQueryHasRuppe`) and, for an item of the game's, of the pouch (`EventQueryCanAddToPorch`), the rupees
// taken (`EventTriggerAddGameDataIntToRupee`), the display closed, the keeper's thanks, then the offer's bought flag: the
// runtime gives the item (the game's own item get) and counts the stock. No, too few rupees, a full pouch: the display
// closed and the keeper's line for it.

import type { ContentPatchFlowOp } from "longshot/content";

import { type Localized, wrapLines } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { TALK, setFlag } from "./flow.ts";
import { type Sale, type SaleOffer, PAGE, saleFlag, saleNames } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/sale.js";

export * from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/sale.js";

/** The keeper's words, in the campaign's languages: `{item}` and `{price}` filled in. */
const WORDS = {
  ask: { en: "What will it be?", fr: "Qu'est-ce qui te ferait plaisir ?" },
  more: { en: "Something else", fr: "Autre chose" },
  nothing: { en: "Nothing", fr: "Rien" },
  price: { en: "{item}: {price} rupees. Buy it?", fr: "{item} : {price} rubis. Tu le prends ?" },
  yes: { en: "Buy", fr: "Acheter" },
  no: { en: "Don't buy", fr: "Ne pas acheter" },
  thanks: { en: "Thank you!", fr: "Merci !" },
  declined: { en: "Maybe next time.", fr: "Une autre fois, peut-être." },
  short: { en: "You don't have enough rupees!", fr: "Tu n'as pas assez de rubis !" },
  full: { en: "You can't carry any more of that.", fr: "Tu ne peux pas en porter plus." },
  bye: { en: "Come again!", fr: "Reviens quand tu veux !" },
} as const;

type Words = { readonly en: string; readonly fr: string };

const said = (l: Localized, lang: string): string => (typeof l === "string" ? l : (l[lang] ?? l.en ?? Object.values(l)[0] ?? ""));

/** Words with the offer's name and price filled in, in each language. */
function fill(w: Words, o?: SaleOffer): Localized {
  const out: { [lang: string]: string } = {};
  for (const lang of ["en", "fr"] as const) {
    // (broken into the message box's lines once the name and price are in: test/textfit.test.ts checks they fit)
    out[lang] = wrapLines(w[lang].replace("{item}", o ? named(o, lang) : "").replace("{price}", o ? String(o.price) : "")).join("\n");
  }
  return out;
}

const named = (o: SaleOffer, lang: string): string => said(o.name, lang) + (o.count > 1 ? ` x${o.count}` : "");

/** What a talk's labels are: by label, the line's text. */
export type Labels = { [label: string]: string | { readonly [lang: string]: string } };

/** The sale's ops for a keeper's talk, to be put before the ops that go on to it, and the event it starts at.
 *  `file`: the talk's message file (`EventFlowMsg/<word>_Talk`); `labels`: its labels, the sale's added; `answers`:
 *  the next answer labels, each question's answers in a row, given the first one's number. */
export function saleOps(sale: Sale, file: string, labels: Labels, answers: (texts: readonly Localized[]) => number): { start: string; ops: ContentPatchFlowOp[] } {
  const { s, shop, offers } = sale;
  const ops: ContentPatchFlowOp[] = [
    { op: "actor", id: "ShopAsk", actor: "GameSystemActor", queries: ["EventQueryTalkChoice2", "EventQueryTalkChoice3", "EventQueryTalkChoice4"] },
    { op: "actor", id: "ShopPurse", actor: "PouchSystemActor", actions: ["EventTriggerAddGameDataIntToRupee"], queries: ["EventQueryHasRuppe", "EventQueryCanAddToPorch"] },
    { op: "actor", id: "ShopRupees", actor: "UISystemActor", actions: ["EventTriggerOpenRupeeDisplay", "EventTriggerCloseRupeeDisplay"] },
    { op: "actor", id: "ShopData", actor: "GameDataActor", actions: ["EventTriggerSetGameDataInt", "EventTriggerExcludeNextTalkChoice"] },
  ];
  const label = (what: string): string => `shop_${shop.id.replace(/-/g, "_")}_${what}`;
  const line = (id: string, what: string, text: Localized, next?: string, extra: object = {}): string => {
    labels[label(what)] = text;
    ops.push({
      op: "action",
      id,
      actor: "Npc_EventStarter",
      action: "EventTalk",
      params: { ...TALK, IsCloseDialog: true, ASName: "", MessageId: `${file}:${label(what)}`, ...extra },
      ...(next ? { next } : {}),
    });
    return id;
  };
  const closeRupees = (id: string, next: string): string => {
    ops.push({ op: "action", id, actor: "UISystemActor", action: "EventTriggerCloseRupeeDisplay", next });
    return id;
  };
  // (the endings every offer shares: from the end, as each op names only the ones before it)
  const no = closeRupees("ShopNo", line("ShopNoLine", "declined", fill(WORDS.declined)));
  const short = closeRupees("ShopShort", line("ShopShortLine", "short", fill(WORDS.short)));
  const full = closeRupees("ShopFull", line("ShopFullLine", "full", fill(WORDS.full)));
  const bye = line("ShopBye", "bye", fill(WORDS.bye));
  // (each offer: its price set, the display opened, its question, the checks, the payment, the thanks, its flag)
  const first = offers.map((o, k) => {
    ops.push(setFlag(`ShopBought${k}`, saleFlag(saleNames.bought(s, k))));
    const thanks = line(`ShopThanks${k}`, "thanks", fill(WORDS.thanks), `ShopBought${k}`);
    const paid = closeRupees(`ShopPaid${k}`, thanks);
    ops.push({
      op: "action",
      id: `ShopPay${k}`,
      actor: "PouchSystemActor",
      action: "EventTriggerAddGameDataIntToRupee",
      params: { IsSignInverse: true, GameDataName: "SimpleShop_Price" },
      next: paid,
    });
    let afford = `ShopPay${k}`;
    if (o.gameItem !== null) {
      // (the game's cases: 0 room, 1 and 2 none, as its SimpleShop flow reads them)
      ops.push({ op: "switch", id: `ShopRoom${k}`, actor: "PouchSystemActor", query: "EventQueryCanAddToPorch", params: { Actor: o.gameItem }, cases: [afford, full, full] });
      afford = `ShopRoom${k}`;
    }
    ops.push({ op: "switch", id: `ShopPurse${k}`, actor: "PouchSystemActor", query: "EventQueryHasRuppe", params: { Value: o.price }, cases: [afford, short] });
    ops.push({ op: "switch", id: `ShopAnswer${k}`, actor: "GameSystemActor", query: "EventQueryTalkChoice2", cases: [`ShopPurse${k}`, no] });
    const yes = answers([fill(WORDS.yes), fill(WORDS.no)]);
    line(`ShopPrice${k}`, `price_${k}`, fill(WORDS.price, o), `ShopAnswer${k}`, { ChoiceNumber: 2, ChoiceLabel1: yes, ChoiceLabel2: yes + 1 });
    ops.push({ op: "action", id: `ShopOpen${k}`, actor: "UISystemActor", action: "EventTriggerOpenRupeeDisplay", params: { IsNeedMaxNum: false, IsWaitChoiceBtnIn: true }, next: `ShopPrice${k}` });
    ops.push({ op: "action", id: `ShopSet${k}`, actor: "GameDataActor", action: "EventTriggerSetGameDataInt", params: { Index: -1, GameDataName: "SimpleShop_Price", Value: o.price }, next: `ShopOpen${k}` });
    return `ShopSet${k}`;
  });
  // (the questions, from the last: three offers each, then on to the next question or no)
  const pages = Math.ceil(offers.length / PAGE);
  let after = bye;
  for (let p = pages - 1; p >= 0; p--) {
    const ks = offers.map((_, k) => k).slice(p * PAGE, p * PAGE + PAGE);
    const n = ks.length + 1;
    const texts = [...ks.map((k) => fill({ en: "{item}", fr: "{item}" }, offers[k])), fill(p === pages - 1 ? WORDS.nothing : WORDS.more)];
    const a = answers(texts);
    ops.push({ op: "switch", id: `ShopWhich${p}`, actor: "GameSystemActor", query: `EventQueryTalkChoice${n}`, cases: [...ks.map((k) => first[k]), after] });
    const choice: { [param: string]: number } = { ChoiceNumber: n };
    texts.forEach((_, i) => (choice[`ChoiceLabel${i + 1}`] = a + i));
    line(`ShopAsk${p}`, `ask_${p}`, fill(WORDS.ask), `ShopWhich${p}`, choice);
    const hide: { [param: string]: string | boolean } = {};
    for (let i = 1; i <= 5; i++) {
      hide[`ChoiceExcludeGameData${i}`] = i <= ks.length ? saleFlag(saleNames.hide(s, ks[i - 1])) : "";
      hide[`IsInvertGameData${i}`] = false;
    }
    ops.push({ op: "action", id: `ShopHide${p}`, actor: "GameDataActor", action: "EventTriggerExcludeNextTalkChoice", params: hide, next: `ShopAsk${p}` });
    after = `ShopHide${p}`;
  }
  const start = shop.greeting ? line("ShopGreeting", "greeting", shop.greeting, after, { IsCloseDialog: false }) : after;
  return { start, ops };
}
