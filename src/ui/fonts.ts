// Inter (assets/fonts/, SIL Open Font License). Importing a font file registers it before the first
// frame, under its family name, "Inter" for all three. `theme.json` sets `font-sans` to it, so text
// uses it unless a style says otherwise. Add a weight here when a style first needs it: 400 is the
// regular weight, 500 `font-medium` and 600 `font-semibold`.

import interMedium from "../../assets/fonts/Inter-Medium.ttf";
import interRegular from "../../assets/fonts/Inter-Regular.ttf";
import interSemiBold from "../../assets/fonts/Inter-SemiBold.ttf";

/** The family name of the registered fonts. */
export const INTER_FAMILY: string = interRegular;
// The other two files register under the same family. Reading them keeps the imports.
export const INTER_WEIGHTS: readonly string[] = [interRegular, interMedium, interSemiBold];
