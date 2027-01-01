interface Options {
  title: string;
}

let count = 0;

export default function start(element: HTMLElement, { title }: Options): void {
  const source = element.querySelector<HTMLElement>(".diagram-source");
  const code = source?.querySelector("code")?.textContent;
  if (!source) return;
  // The styles hide the code while the picture is on its way. This shows it again.
  const showCode = () => source.classList.add("diagram-failed");
  if (!code) return showCode();

  const picture = document.createElement("div");
  picture.className = "diagram-picture";
  picture.setAttribute("role", "img");
  picture.setAttribute("aria-label", title);

  async function draw(): Promise<void> {
    // Mermaid is large, so it loads only when a diagram comes near the screen.
    const { default: mermaid } = await import("mermaid");
    mermaid.initialize({
      startOnLoad: false,
      securityLevel: "strict",
      theme: "base",
      // The real name, because Mermaid measures text with it. "inherit" gives boxes that are too small.
      fontFamily: getComputedStyle(element).fontFamily,
      themeVariables: themeVariables(),
      flowchart: { useMaxWidth: false, padding: 10, minNodeWidth: 80, nodeSpacing: 20, rankSpacing: 36 },
    });
    await document.fonts.ready;
    const { svg } = await mermaid.render(`diagram-${++count}`, code!);
    picture.innerHTML = svg;
    // The code stays if drawing fails, because it is replaced only now.
    source!.replaceWith(picture);
  }
  const redraw = () => draw().catch((error: unknown) => {
    showCode();
    console.error(`Couldn't draw "${title}"`, error);
  });

  const observer = new IntersectionObserver(
    ([entry]) => {
      if (!entry?.isIntersecting) return;
      observer.disconnect();
      void redraw();
      // Mermaid writes colours into the picture, so a new theme needs a new picture.
      new MutationObserver(redraw).observe(document.documentElement, { attributeFilter: ["style"] });
      matchMedia("(prefers-color-scheme: dark)").addEventListener("change", redraw);
    },
    { rootMargin: "300px" },
  );
  observer.observe(element);
}

/** Reads the site's theme through its public properties. */
function themeVariables(): Record<string, string> {
  const probe = document.body.appendChild(document.createElement("span"));
  const color = (name: string) => {
    probe.style.color = `var(--dw-color-${name})`;
    return getComputedStyle(probe).color;
  };
  const variables = {
    fontSize: "15px",
    background: color("background"),
    primaryColor: color("raised"),
    primaryTextColor: color("text"),
    primaryBorderColor: color("border"),
    lineColor: color("muted"),
    textColor: color("text"),
    edgeLabelBackground: color("background"),
    tertiaryColor: color("surface"),
    clusterBkg: color("surface"),
    clusterBorder: color("border"),
    titleColor: color("muted"),
  };
  probe.remove();
  return variables;
}
