// The ops a talk's event flow is made of, as the game's talks write them: shared by the dialogs' talks
// (content.ts) and the shops' sales in them (sale.ts), beside it.

import type { ContentPatchFlowOp } from "longshot/content";

/** An `EventTalk`'s params as the game's talks write them, but the message, its animation and whether the box closes
 *  after it (the last line). */
export const TALK = {
  IsWaitEnd: true,
  EndDialogOption: 0,
  IsAnimeDriven: false,
  IsPlayASAllSlot: false,
  ChoiceNumber: 0,
  ChoiceLabel1: 0,
  ChoiceLabel2: 0,
  ChoiceLabel3: 0,
  ChoiceLabel4: 0,
  ChoiceDefaultNo: 0,
  ChoiceCancelNo: 0,
  IsNotBecomeSpeaker: false,
  ChangeMstxtForActor: false,
  IsAnonymous: false,
  NotPlayLipSyncAnim: false,
  IsOverrideStyle: false,
  OverrideStyle: 0,
  IsNotOpenIfSkipedMostRecent: false,
  MaintainPerformanceState: 0,
} as const;

/** A content flag set (`flagId`, the campaign's own), then `next`. */
export const setFlag = (id: string, flagId: string, next?: string): ContentPatchFlowOp => ({
  op: "action",
  id,
  actor: "GameDataActor",
  action: "EventTriggerSetGameDataBool",
  params: { GameDataName: flagId.includes(":") ? flagId : `:${flagId}`, Value: true, Index: -1 },
  ...(next ? { next } : {}),
});

