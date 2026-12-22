// « Lancer les commandes de ce projet ? » : what a file of the repository asks its copies to run, read
// by the user before the first run and again once it changes. Asked by « Lancer » in a copy and by
// « Préparer à nouveau ».
import type { Confirmation } from "../../components/Dialog";
import { t } from "../../i18n";
import { launchApi } from "./api";

/** True once there is nothing to ask, or the user agreed. */
export async function commandsAgreed(
  of: { repository: string } | { folder: string },
  confirm: (confirmation: Confirmation) => void,
): Promise<boolean> {
  const commands = await launchApi.commandsToConfirm(of);
  if (commands === null) return true;
  const agreed = await new Promise<boolean>((resolve) =>
    confirm({
      title: t("Lancer les commandes de ce projet ?"),
      message: commands.sentence,
      action: t("Lancer les commandes"),
      destructive: false,
      run: () => resolve(true),
      cancel: () => resolve(false),
    }),
  );
  if (agreed) await launchApi.confirmCommands(commands);
  return agreed;
}
