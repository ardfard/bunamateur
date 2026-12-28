/** IANA timezone of this device, or null when the browser does not report one. */
export function getBrowserTimezone(): string | null {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || null
  } catch {
    return null
  }
}

function canonicalTimezone(name: string): string {
  try {
    return Intl.DateTimeFormat(undefined, { timeZone: name }).resolvedOptions().timeZone
  } catch {
    return name
  }
}

/** True when both names mean the same zone here (e.g. Asia/Calcutta and Asia/Kolkata in Chromium). */
export function isSameTimezone(a: string, b: string): boolean {
  return a === b || canonicalTimezone(a) === canonicalTimezone(b)
}

/** Timezones to offer in a picker. Always includes UTC and every name in `extra`. */
export function listTimezones(extra: (string | null)[] = []): string[] {
  let supported: string[] = []
  try {
    supported = Intl.supportedValuesOf('timeZone')
  } catch {
    // Older browsers: offer only the names we already know about
  }
  const names = new Set([...supported, 'UTC'])
  for (const name of extra) {
    if (name) names.add(name)
  }
  return [...names].sort()
}
