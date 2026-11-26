// Armazenamento (L05): nomes dos tipos de mídia. Sem IO (testado em storage.test.ts).
import { t } from "./i18n";

export const KIND_LABEL: Record<string, string> = {
  image: t("Fotos"),
  video: t("Vídeos"),
  audio: t("Áudios"),
  voice_note: t("Mensagens de voz"),
  document: t("Documentos"),
  sticker: t("Figurinhas"),
  avatar: t("Fotos de perfil"),
};
