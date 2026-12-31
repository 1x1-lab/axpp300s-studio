const prevValidMap = new WeakMap<HTMLInputElement, string>();

/**
 * 校验文本是否符合非负数值格式、小数位数上限且不超过 max
 */
export function isValidLiveValue(text: string, max: number, decimals: number): boolean {
  if (text === "") return true;
  if (decimals > 0) {
    if (text === ".") return true;
    const re = new RegExp(`^\\d*(\\.\\d{0,${decimals}})?$`);
    if (!re.test(text)) return false;
  } else {
    if (!/^\d+$/.test(text)) return false;
  }
  // 禁止无意义连续前导零（如 0000）
  if (/^00/.test(text)) return false;

  const num = Number(text);
  if (!Number.isFinite(num)) return false;
  return num <= max + 1e-9;
}

/**
 * 记录聚焦时的合法值，供输入法异常提交时回滚
 */
export function rememberValidValue(e: Event): void {
  const el = e.target as HTMLInputElement;
  prevValidMap.set(el, el.value);
}

/**
 * beforeinput 拦截：预判本次输入/粘贴后的结果，一旦超限或格式非法直接阻止输入（不改写为上限值）
 */
export function guardBeforeInput(e: Event, max: number, decimals = 2): void {
  const ie = e as InputEvent;
  const el = e.target as HTMLInputElement;
  prevValidMap.set(el, el.value);

  const inputType = ie.inputType || "";
  // 删除、剪切、撤销、重做始终放行
  if (inputType.startsWith("delete") || inputType.startsWith("history")) {
    return;
  }

  // 仅拦截明确带入文本的输入或粘贴；输入法组合态交给 @input 兜底回滚
  if (inputType === "insertCompositionText") {
    return;
  }

  const inserted = ie.data ?? ie.dataTransfer?.getData("text/plain") ?? "";
  if (inserted === "") return;

  const start = el.selectionStart ?? el.value.length;
  const end = el.selectionEnd ?? el.value.length;
  const predicted = el.value.slice(0, start) + inserted + el.value.slice(end);

  if (!isValidLiveValue(predicted, max, decimals)) {
    ie.preventDefault();
  }
}

/**
 * @input 兜底校验：若输入法组合提交绕过了 beforeinput 且结果超限，立即回滚到上一个合法文本
 */
export function guardInputString(e: Event, max: number, decimals = 2): string {
  const el = e.target as HTMLInputElement;
  if (!isValidLiveValue(el.value, max, decimals)) {
    const prev = prevValidMap.get(el) ?? "";
    el.value = prev;
    return prev;
  }
  prevValidMap.set(el, el.value);
  return el.value;
}

/**
 * @input 数值版：回滚非法/超限输入，返回当前合法数值（空串或 "." 时返回 null 避免提前覆写）
 */
export function guardInputNumber(e: Event, max: number, decimals = 2): number | null {
  const validStr = guardInputString(e, max, decimals);
  if (validStr === "" || validStr === ".") return null;
  const num = Number(validStr);
  return Number.isFinite(num) ? num : null;
}

/**
 * 失焦或提交时做最终 [min, max] 格式化
 */
export function formatFinalString(
  raw: string | number,
  min: number,
  max: number,
  decimals = 2
): string {
  const num = Number(raw);
  const clamped = Number.isFinite(num) ? Math.min(max, Math.max(min, num)) : min;
  return decimals > 0 ? clamped.toFixed(decimals) : String(Math.round(clamped));
}

export function formatFinalNumber(
  e: Event,
  min: number,
  max: number,
  decimals = 2
): number {
  const el = e.target as HTMLInputElement;
  const formatted = formatFinalString(el.value, min, max, decimals);
  el.value = formatted;
  prevValidMap.set(el, formatted);
  return Number(formatted);
}
