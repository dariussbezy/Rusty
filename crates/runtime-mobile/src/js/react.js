// A small React-like layer over `phoenix.ui.openPage({ root })`: JSX (or `h`) with function
// components, `useState`, `useRef` and `useEffect`, and Valenced's Design component names, drawn
// with Discord's own groups, rows and buttons. Every state change builds the page again and
// redraws it in place.
(function (ui) {
  "use strict";

  const Fragment = Symbol.for("rusty.fragment");

  function h(type, props) {
    const children = [];
    for (let i = 2; i < arguments.length; i++) children.push(arguments[i]);
    return { type, props: props || {}, children };
  }

  function flat(list, out) {
    for (const item of list) {
      if (Array.isArray(item)) flat(item, out);
      else if (item !== null && item !== undefined && item !== false && item !== true) out.push(item);
    }
    return out;
  }

  // `CopyIcon` or `copy` to Discord's drawable, `res://ic_mana_copy`. Links and `res://` stay.
  function icon(name) {
    if (typeof name !== "string" || !name) return undefined;
    if (name.includes("://")) return name;
    const base = name.replace(/Icon$/, "");
    const snake = base.replace(/([a-z0-9])([A-Z])/g, "$1_$2").replace(/[\s-]+/g, "_").toLowerCase();
    return "res://ic_mana_" + snake;
  }

  function space(spacing) {
    if (typeof spacing === "string") return spacing;
    const n = typeof spacing === "number" ? spacing : 8;
    if (n <= 0) return "none";
    if (n <= 4) return "xs";
    if (n <= 8) return "sm";
    if (n <= 16) return "md";
    if (n <= 24) return "lg";
    return "xl";
  }

  function textOf(children) {
    return flat(children, []).map(String).join("");
  }

  function textStyle(variant, color) {
    const v = String(variant || "");
    const c = String(color || "");
    if (v.startsWith("heading")) return "heading";
    if (v.startsWith("text-xs") || v.startsWith("eyebrow")) return "label";
    if (v.includes("code")) return "code";
    if (c.includes("muted") || c.includes("subtle") || c.includes("secondary")) return "muted";
    return "body";
  }

  function variantOf(variant) {
    if (variant === "danger" || variant === "destructive" || variant === "critical") return "destructive";
    if (variant === "secondary" || variant === "tertiary") return variant;
    return "primary";
  }

  // The page whose components are rendering, with its hooks in call order.
  let current = null;

  function hook(init) {
    if (!current) throw new Error("hooks run only inside a component that phoenix.ui.render draws");
    const page = current;
    const at = page.hook++;
    if (page.hooks.length <= at) page.hooks.push(init());
    return { page, at };
  }

  function useState(initial) {
    const { page, at } = hook(() => ({
      value: typeof initial === "function" ? initial() : initial,
    }));
    const slot = page.hooks[at];
    const set = next => {
      const value = typeof next === "function" ? next(slot.value) : next;
      if (Object.is(value, slot.value)) return;
      slot.value = value;
      page.schedule();
    };
    return [slot.value, set];
  }

  function useReducer(reducer, initial) {
    const [state, setState] = useState(initial);
    return [state, action => setState(prev => reducer(prev, action))];
  }

  function useRef(initial) {
    const { page, at } = hook(() => ({ current: initial }));
    return page.hooks[at];
  }

  function changed(a, b) {
    return !a || !b || a.length !== b.length || a.some((dep, i) => !Object.is(dep, b[i]));
  }

  function useEffect(effect, deps) {
    const { page, at } = hook(() => ({ deps: undefined, cleanup: undefined }));
    const slot = page.hooks[at];
    if (deps === undefined || changed(slot.deps, deps)) {
      slot.deps = deps;
      page.effects.push(() => {
        if (typeof slot.cleanup === "function") slot.cleanup();
        const cleanup = effect();
        slot.cleanup = cleanup;
      });
    }
  }

  function useMemo(make, deps) {
    const { page, at } = hook(() => ({ deps: undefined, value: undefined }));
    const slot = page.hooks[at];
    if (changed(slot.deps, deps)) {
      slot.deps = deps;
      slot.value = make();
    }
    return slot.value;
  }

  function useCallback(fn, deps) {
    return useMemo(() => fn, deps);
  }

  function row(props, trailing, extra) {
    return Object.assign(
      {
        type: "tableRow",
        label: typeof props.label === "string" ? props.label : textOf([props.label]),
        subLabel:
          props.subLabel === undefined || props.subLabel === null
            ? undefined
            : typeof props.subLabel === "string"
              ? props.subLabel
              : textOf([props.subLabel]),
        icon: icon(props.icon),
        trailing,
        danger: props.variant === "danger",
        disabled: !!props.disabled,
      },
      extra,
    );
  }

  // Valenced's Design components, by name.
  const components = {
    Stack(props) {
      return {
        type: props.direction === "horizontal" ? "row" : "column",
        gap: space(props.spacing),
        align: props.align,
        children: props.children,
      };
    },
    View(props) {
      return { type: "column", gap: "none", children: props.children };
    },
    ScrollView(props) {
      return { type: "column", gap: space(props.spacing ?? 16), children: props.children };
    },
    Text(props) {
      return {
        type: "text",
        text: textOf(props.children),
        style: textStyle(props.variant, props.color),
      };
    },
    TableRowGroup(props) {
      return {
        type: "group",
        title: props.title,
        description: props.description,
        children: props.children,
      };
    },
    TableRow(props) {
      let trailing;
      if (props.arrow) trailing = "arrow";
      else if (typeof props.trailing === "string") trailing = { value: props.trailing };
      return row(props, trailing, { onPress: props.onPress });
    },
    TableSwitchRow(props) {
      return row(props, { switch: !!props.value }, {
        onChange: props.onValueChange,
      });
    },
    TableCheckboxRow(props) {
      return row(props, { checkbox: !!props.checked }, {
        onChange: () => props.onPress && props.onPress(),
      });
    },
    TableRadioRow(props) {
      return row(props, { radio: !!props.selected }, {
        onChange: () => props.onPress && props.onPress(),
      });
    },
    TableRadioGroup(props) {
      // Each TableRadioRow child is checked when its value is the group's.
      const rows = flat([props.children], []).map(child =>
        child && child.type === components.TableRadioRow
          ? h(components.TableRadioRow, Object.assign({}, child.props, {
              selected: child.props.value === props.value,
              onPress: () => props.onChange && props.onChange(child.props.value),
            }))
          : child,
      );
      return { type: "group", title: props.title, description: props.description, children: rows };
    },
    Button(props) {
      return {
        type: "button",
        text: props.text || textOf(props.children),
        icon: icon(props.icon),
        variant: variantOf(props.variant),
        size: props.size === "sm" || props.size === "lg" ? props.size : "md",
        disabled: !!(props.disabled || props.loading),
        grow: props.grow ?? props.size !== "sm",
        onPress: props.onPress,
      };
    },
    IconButton(props) {
      return {
        type: "button",
        text: "",
        icon: icon(props.icon),
        variant: variantOf(props.variant),
        size: props.size === "lg" ? "lg" : "sm",
        disabled: !!props.disabled,
        onPress: props.onPress,
      };
    },
    TextInput(props) {
      const input = {
        type: "input",
        value: props.value ?? props.defaultValue,
        placeholder: props.placeholder,
        multiline: !!props.multiline,
        onChange: props.onChange,
      };
      if (!props.label) return input;
      return {
        type: "column",
        gap: "xs",
        children: [{ type: "text", text: props.label, style: "label" }, input],
      };
    },
    SearchInput(props) {
      return Object.assign(components.TextInput(props), { search: true });
    },
    Divider() {
      return { type: "divider" };
    },
    Image(props) {
      const source = props.source;
      return {
        type: "image",
        url: typeof source === "string" ? source : source && source.uri,
        width: props.width ?? (props.style && props.style.width),
        height: props.height ?? (props.style && props.style.height),
      };
    },
  };

  // An element tree as the nodes openPage takes.
  function toNodes(element, out) {
    if (element === null || element === undefined || element === false || element === true) return out;
    if (Array.isArray(element)) {
      for (const item of element) toNodes(item, out);
      return out;
    }
    if (typeof element === "string" || typeof element === "number") {
      out.push({ type: "text", text: String(element) });
      return out;
    }
    if (element.type === Fragment) return toNodes(element.children, out);
    if (typeof element.type === "function") {
      const props = Object.assign({}, element.props, {
        children: element.children.length === 1 ? element.children[0] : element.children,
      });
      return toNodes(element.type(props), out);
    }
    if (typeof element.type === "string" && element.type in components) {
      return toNodes(h(components[element.type], element.props, ...element.children), out);
    }
    // A node openPage takes as it is.
    const node = Object.assign({}, element);
    if (node.children !== undefined) node.children = toNodes(node.children, []);
    out.push(node);
    return out;
  }

  // Draws `Component` as a page titled `title`, drawn again whenever its state changes.
  function render(title, Component, props) {
    const page = {
      hooks: [],
      hook: 0,
      effects: [],
      handle: null,
      pending: false,
      closed: false,
      schedule() {
        if (page.pending || page.closed) return;
        page.pending = true;
        Promise.resolve().then(() => {
          page.pending = false;
          if (!page.closed) page.handle.update(build());
        });
      },
    };
    function build() {
      current = page;
      page.hook = 0;
      page.effects = [];
      let nodes;
      try {
        nodes = toNodes(h(Component, props || {}), []);
      } finally {
        current = null;
      }
      const effects = page.effects;
      Promise.resolve().then(() => effects.forEach(run => run()));
      return nodes.length === 1 && nodes[0].type === "column" ? nodes[0] : { type: "column", gap: "lg", children: nodes };
    }
    page.handle = ui.openPage({ title, root: build() });
    return {
      update() {
        page.schedule();
      },
      close() {
        page.closed = true;
        for (const slot of page.hooks) {
          if (slot && typeof slot.cleanup === "function") slot.cleanup();
        }
        page.handle.close();
      },
    };
  }

  ui.h = h;
  ui.Fragment = Fragment;
  ui.icon = icon;
  ui.components = components;
  ui.useState = useState;
  ui.useReducer = useReducer;
  ui.useRef = useRef;
  ui.useEffect = useEffect;
  ui.useMemo = useMemo;
  ui.useCallback = useCallback;
  ui.render = render;
})
