import { defineBlock, definePlugin, html } from "docweave/plugin";

/**
 * Draws the Mermaid code inside it. The build shows the code itself, so the
 * page is complete without JavaScript. The browser then draws the picture.
 */
const diagram = defineBlock({
  name: "diagram",
  options: { title: { kind: "text", required: true } },
  children: ["markdown"],
  text: ({ title }) => title,
  render: ({ options: { title }, children }) => html`
<figure class="diagram">
  <div class="diagram-source">${children}</div>
  <figcaption>${title}</figcaption>
</figure>`,
  styles: new URL("./diagram.css", import.meta.url),
  client: new URL("./diagram.client.ts", import.meta.url),
});

export default definePlugin({
  name: "docweave-diagram",
  api: 1,
  setup: () => ({ blocks: [diagram] }),
});
