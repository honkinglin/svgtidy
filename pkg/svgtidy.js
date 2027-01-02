/* @ts-self-types="./svgtidy.d.ts" */
import * as wasm from "./svgtidy_bg.wasm";
import { __wbg_set_wasm } from "./svgtidy_bg.js";

__wbg_set_wasm(wasm);
wasm.__wbindgen_start();
export {
    CliConfig, optimize, optimizeWithStats, plugins
} from "./svgtidy_bg.js";
