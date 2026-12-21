// What the window shows of « Suivi » outside its page.
import type { AppState } from "../types";

/** The « À valider » items not ticked yet, next to « Suivi » in the sidebar. */
export function useValidationCount(_state: AppState): number {
  return 0;
}
