import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// 相對路徑，才能放在 GitHub Pages 的子目錄
export default defineConfig({ base: "./", plugins: [react()] });
