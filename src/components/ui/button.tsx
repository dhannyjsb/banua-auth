// Adapted from shadcn/ui Button (MIT)
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import { twMerge } from "tailwind-merge";
import type { ComponentProps } from "react";

const variants = cva(
  "inline-flex items-center justify-center rounded-lg transition-colors hover:bg-[var(--hover)] cursor-pointer disabled:pointer-events-none",
  {
    variants: {
      size: { icon: "size-9", default: "px-3 h-9 text-sm font-medium gap-2" },
    },
    defaultVariants: { size: "default" },
  },
);
export function Button({
  className,
  size,
  asChild = false,
  ...props
}: ComponentProps<"button"> &
  VariantProps<typeof variants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot : "button";
  return <Comp className={twMerge(variants({ size }), className)} {...props} />;
}
