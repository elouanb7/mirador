// The bench's page: the shell is replaced first, then the interface starts as it does in the app.
import { connectBench } from "./bridge";

connectBench();
await import("../main");

export {};
