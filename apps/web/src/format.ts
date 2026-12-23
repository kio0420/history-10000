export function yearLabel(year: number) {
  return year < 0 ? `公元前 ${-year} 年` : `公元 ${year} 年`;
}

export function people(count: number) {
  return count >= 10_000 ? `${Math.round(count / 10_000).toLocaleString()} 萬` : count.toLocaleString();
}

export function percent(share: number) {
  return `${Math.round(share * 100)}%`;
}
