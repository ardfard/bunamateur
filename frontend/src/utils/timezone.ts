/** IANA timezone of this device, or null when the browser does not report one. */
export function getBrowserTimezone(): string | null {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || null
  } catch {
    return null
  }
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
