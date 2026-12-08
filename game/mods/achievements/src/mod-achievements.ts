import { ArgumentError, ContextError, LimitError } from "longshot";
import mods from "longshot/mods";
import type { Achievement } from "./catalog.ts";
import type { ModAchievementDefinition } from "./index.ts";

type Registration = {
  readonly owner: string;
  readonly instance: number;
  readonly entry: Achievement & { readonly target: number; readonly text: NonNullable<Achievement["text"]> };
  count: number;
};

export const registrations = new Map<string, Registration>();

function activeInstance(id: string): number | null {
  return typeof mods.instance === "function" ? mods.instance(id) : mods.running(id) ? 0 : null;
}

export function ownedId(id: string): { owner: string; instance: number; key: string } {
  const owner = mods.caller();
  if (owner === null) throw new ContextError("This achievement API is for other mods to call.");
  if (typeof id !== "string" || !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(id)) {
    throw new ArgumentError("An achievement id uses 1–64 lowercase letters, digits, hyphens or underscores and starts with a letter or digit.");
  }
  const instance = activeInstance(owner);
  if (instance === null) throw new ContextError("The calling mod is no longer running.");
  return { owner, instance, key: owner + ":" + id };
}

function text(value: string, field: string, limit: number): string {
  if (typeof value !== "string" || !value.trim() || value.length > limit) {
    throw new ArgumentError("An achievement " + field + " has 1–" + limit + " characters.");
  }
  return value.trim();
}

export function registerDefinition(definition: ModAchievementDefinition): Registration {
  if (!definition || typeof definition !== "object" || Array.isArray(definition)) {
    throw new ArgumentError("Register an achievement with a definition object.");
  }
  const { owner, instance, key } = ownedId(definition.id);
  const { tier, target = 1, track = target > 1, hidden = false, hint } = definition;
  if (tier !== "green" && tier !== "blue" && tier !== "red") {
    throw new ArgumentError("A mod achievement's tier is green, blue or red.");
  }
  if (!Number.isSafeInteger(target) || target < 1) {
    throw new ArgumentError("An achievement target is a positive whole number.");
  }
  if (typeof track !== "boolean" || typeof hidden !== "boolean") {
    throw new ArgumentError("Achievement track and hidden options are true or false.");
  }
  const labels = {
    title: text(definition.title, "title", 100),
    description: text(definition.description, "description", 360),
    hint: hint === undefined ? undefined : text(hint, "hint", 360),
  };
  const existing = registrations.get(key);
  if (existing) {
    const entry = existing.entry;
    if (entry.tier === tier && entry.target === target && entry.track === track && entry.hidden === hidden
      && entry.text.title === labels.title && entry.text.description === labels.description
      && entry.text.hint === labels.hint) return existing;
  } else {
    if (registrations.size >= 256) throw new LimitError("There are already 256 registered mod achievements.");
    let owned = 0;
    for (const registration of registrations.values()) {
      if (registration.owner === owner) owned++;
    }
    if (owned >= 64) throw new LimitError("A mod can register up to 64 achievements.");
  }
  const registration = {
    owner,
    instance,
    entry: { id: key, tier, target, track, hidden, text: labels },
    count: Math.min(existing?.count ?? 0, target),
  };
  registrations.set(key, registration);
  return registration;
}

export function pruneRegistrations(): boolean {
  const owners = new Map<string, number | null>();
  let removed = false;
  for (const [key, { owner, instance }] of registrations) {
    if (!owners.has(owner)) owners.set(owner, activeInstance(owner));
    if (owners.get(owner) !== instance) {
      registrations.delete(key);
      removed = true;
    }
  }
  return removed;
}
