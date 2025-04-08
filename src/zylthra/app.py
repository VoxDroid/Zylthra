import sys
import os
import sqlite3
import json
from PyQt6.QtWidgets import (QApplication, QMainWindow, QWidget, QVBoxLayout, QHBoxLayout, 
                             QLabel, QLineEdit, QComboBox, QSlider, QPushButton, QCheckBox, 
                             QFileDialog, QProgressBar, QTabWidget, QScrollArea, QGroupBox, 
                             QToolTip, QMessageBox, QListWidget, QListWidgetItem, QInputDialog,
                             QTextEdit)
from PyQt6.QtCore import Qt, QThread, pyqtSignal, QObject, QPoint
from PyQt6.QtGui import QColor, QPalette, QFont, QIcon
import pandas as pd
from datetime import datetime
from datallm import DataLLM
import re
import qtawesome as qta
import webbrowser
import requests
from packaging import version  
import platform

CURRENT_VERSION = "2.1.0"  
GITHUB_REPO = "VoxDroid/Zylthra"  

class VersionChecker(QThread):
    update_available = pyqtSignal(str, str)  
    error_occurred = pyqtSignal(str) 

    def run(self):
        try:
            url = f"https://api.github.com/repos/{GITHUB_REPO}/releases/latest"
            response = requests.get(url, timeout=5)
            response.raise_for_status()
            data = response.json()
            latest_version = data["tag_name"].lstrip("v")
            release_url = data["html_url"]
            if version.parse(latest_version) > version.parse(CURRENT_VERSION):
                self.update_available.emit(latest_version, release_url)
        except requests.exceptions.ConnectionError:
            self.error_occurred.emit("No internet connection. Update check failed.")
        except requests.exceptions.RequestException as e:
            self.error_occurred.emit(f"Failed to check for updates: {str(e)}")

# Dark gray/black/silver theme
def set_dark_theme(app):
    palette = QPalette()
    palette.setColor(QPalette.ColorRole.Window, QColor(30, 30, 30))
    palette.setColor(QPalette.ColorRole.WindowText, QColor(200, 200, 200))
    palette.setColor(QPalette.ColorRole.Base, QColor(40, 40, 40))
    palette.setColor(QPalette.ColorRole.Text, QColor(200, 200, 200))
    palette.setColor(QPalette.ColorRole.Button, QColor(50, 50, 50))
    palette.setColor(QPalette.ColorRole.ButtonText, QColor(200, 200, 200))
    palette.setColor(QPalette.ColorRole.Highlight, QColor(100, 100, 150))
    palette.setColor(QPalette.ColorRole.PlaceholderText, QColor(120, 120, 120))
    app.setPalette(palette)
    app.setFont(QFont("Poppins", 10))

# Worker for dataset generation
class GeneratorWorker(QObject):
    progress = pyqtSignal(int)
    finished = pyqtSignal(pd.DataFrame)
    error = pyqtSignal(str)

    def __init__(self, datallm, data_rows, data_description, columns, max_iterations, include_id, temperature, model):
        super().__init__()
        self.datallm = datallm
        self.data_rows = data_rows
        self.data_description = data_description
        self.columns = columns
        self.max_iterations = max_iterations
        self.include_id = include_id
        self.temperature = temperature
        self.model = model
        self._running = True

    def stop(self):
        self._running = False

    def run(self):
        try:
            batch_size = 100
            total_batches = (self.data_rows + batch_size - 1) // batch_size
            all_data = []

            for batch in range(total_batches):
                if not self._running:
                    raise RuntimeError("Generation terminated by user.")
                rows_to_generate = min(batch_size, self.data_rows - (batch * batch_size))
                synthetic_data = self.datallm.mock(
                    n=rows_to_generate,
                    data_description=self.data_description,
                    columns=self.columns,
                    progress_bar=False,
                    temperature=self.temperature,
                    model=self.model if self.model != "default" else None
                )
                all_data.append(synthetic_data)
                self.progress.emit(min((batch + 1) * batch_size, self.data_rows))

            synthetic_data = pd.concat(all_data, ignore_index=True)
            
            for i in range(len(synthetic_data)):
                if not self._running:
                    raise RuntimeError("Generation terminated by user.")
                for col in [c for c in self.columns.keys() if c.startswith("input_part")]:
                    synthetic_data.at[i, 'input'] = self.generate_complete_text(
                        synthetic_data.at[i, col], "Continue the query.", self.data_description
                    )
                for col in [c for c in self.columns.keys() if c.startswith("output_part")]:
                    synthetic_data.at[i, 'output'] = self.generate_complete_text(
                        synthetic_data.at[i, col], "Continue the response.", self.data_description
                    )
                self.progress.emit(i + 1)

            part_cols = [c for c in self.columns.keys() if "part" in c]
            synthetic_data = synthetic_data.drop(columns=part_cols)
            if self.include_id:
                synthetic_data.insert(0, 'id', range(1, len(synthetic_data) + 1))
            self.finished.emit(synthetic_data)
        except Exception as e:
            self.error.emit(str(e))

    def generate_complete_text(self, initial_text, prompt, data_description):
        complete_text = initial_text
        iterations = 0
        while not self.is_complete_sentence(complete_text) and iterations < self.max_iterations and self._running:
            additional_part = self.datallm.enrich(
                data=pd.DataFrame({'text': [complete_text]}),
                prompt=prompt,
                data_description=data_description,
                dtype="string",
                max_tokens=64,
                progress_bar=False
            )
            complete_text += " " + additional_part.iloc[0]
            iterations += 1
        return complete_text

    def is_complete_sentence(self, text):
        return bool(re.search(r'(?<!\w\.\w.)(?<![A-Z][a-z]\.)(?<=\.|\!|\?)\s*$', text))

# Worker for starting generation (validation + setup)
class StartGenerationWorker(QObject):
    start = pyqtSignal(dict)
    error = pyqtSignal(str)

    def __init__(self, api_key, desc_input, columns, custom_row_input, row_combo, custom_row_check, 
                 temp_slider, model_combo, iter_slider, id_check):
        super().__init__()
        self.api_key = api_key
        self.desc_input = desc_input
        self.columns = columns
        self.custom_row_input = custom_row_input
        self.row_combo = row_combo
        self.custom_row_check = custom_row_check
        self.temp_slider = temp_slider
        self.model_combo = model_combo
        self.iter_slider = iter_slider
        self.id_check = id_check

    def run(self):
        try:
            if not self.api_key:
                raise ValueError("Please enter an API key.")
            if not self.validate_api_key(self.api_key):
                raise ValueError("Invalid DataLLM API key. Please check and try again.")
            if not self.desc_input.strip():
                raise ValueError("Please provide a dataset description.")
            
            column_names = [col["name"] for col in self.columns]
            if len(column_names) != len(set(column_names)):
                duplicates = [name for name in column_names if column_names.count(name) > 1]
                raise ValueError(f"Duplicate column names detected: {', '.join(set(duplicates))}")
            if not all(name.strip() for name in column_names):
                raise ValueError("All column names must be non-empty.")
            for col in self.columns:
                try:
                    max_tokens = int(col["max_tokens"])
                    if not (1 <= max_tokens <= 64):
                        raise ValueError("Max tokens must be between 1 and 64.")
                except ValueError:
                    raise ValueError("Max tokens must be a valid integer.")

            datallm = DataLLM(api_key=self.api_key, base_url='https://data.mostly.ai')
            columns_dict = {}
            for i, col in enumerate(self.columns):
                name = col["name"]
                col_key = f"{name}_part{i+1}" if name in ["input", "output"] else name
                column_config = {"prompt": col["prompt"], "dtype": col["dtype"], "max_tokens": int(col["max_tokens"])}
                if col["regex"]:
                    column_config["regex"] = col["regex"]
                if col["dtype"] == "category" and col["categories"]:
                    column_config["categories"] = [cat.strip() for cat in col["categories"].split(",")]
                columns_dict[col_key] = column_config

            data_rows = int(self.custom_row_input) if self.custom_row_check else int(self.row_combo)
            if data_rows <= 0:
                raise ValueError("Number of rows must be greater than 0.")

            temperature = self.temp_slider / 100.0
            model = self.model_combo
            max_iterations = self.iter_slider
            include_id = self.id_check

            self.start.emit({
                "datallm": datallm,
                "data_rows": data_rows,
                "data_description": self.desc_input,
                "columns": columns_dict,
                "max_iterations": max_iterations,
                "include_id": include_id,
                "temperature": temperature,
                "model": model
            })
        except Exception as e:
            self.error.emit(str(e))

    def validate_api_key(self, api_key):
        try:
            datallm = DataLLM(api_key=api_key, base_url='https://data.mostly.ai')
            datallm.mock(n=1, data_description="test", columns={"test": {"prompt": "test", "dtype": "string"}}, progress_bar=False)
            return True
        except Exception:
            return False

# Worker for saving configuration
class SaveConfigWorker(QObject):
    finished = pyqtSignal()
    error = pyqtSignal(str)

    def __init__(self, db_path, config_name, config):
        super().__init__()
        self.db_path = db_path
        self.config_name = config_name
        self.config = config

    def run(self):
        try:
            os.makedirs(os.path.dirname(self.db_path), exist_ok=True)
            if not os.path.exists(self.db_path):
                with sqlite3.connect(self.db_path) as conn:
                    conn.execute("CREATE TABLE IF NOT EXISTS configurations (name TEXT PRIMARY KEY, config TEXT NOT NULL)")
            with sqlite3.connect(self.db_path) as conn:
                cursor = conn.execute("SELECT name FROM configurations WHERE name = ?", (self.config_name,))
                if cursor.fetchone():
                    raise ValueError(f"Configuration '{self.config_name}' already exists.")
                conn.execute("INSERT INTO configurations (name, config) VALUES (?, ?)",
                             (self.config_name, json.dumps(self.config)))
            self.finished.emit()
        except Exception as e:
            self.error.emit(str(e))

# Worker for loading configuration
class LoadConfigWorker(QObject):
    finished = pyqtSignal(dict)
    error = pyqtSignal(str)

    def __init__(self, db_path, config_name):
        super().__init__()
        self.db_path = db_path
        self.config_name = config_name

    def run(self):
        try:
            os.makedirs(os.path.dirname(self.db_path), exist_ok=True)
            if not os.path.exists(self.db_path):
                with sqlite3.connect(self.db_path) as conn:
                    conn.execute("CREATE TABLE IF NOT EXISTS configurations (name TEXT PRIMARY KEY, config TEXT NOT NULL)")
            with sqlite3.connect(self.db_path) as conn:
                cursor = conn.execute("SELECT config FROM configurations WHERE name = ?", (self.config_name,))
                result = cursor.fetchone()
                if result:
                    self.finished.emit(json.loads(result[0]))
                else:
                    self.error.emit(f"Configuration '{self.config_name}' not found.")
        except Exception as e:
            self.error.emit(str(e))

# Worker for deleting configuration
class DeleteConfigWorker(QObject):
    finished = pyqtSignal()
    error = pyqtSignal(str)

    def __init__(self, db_path, config_name):
        super().__init__()
        self.db_path = db_path
        self.config_name = config_name

    def run(self):
        try:
            os.makedirs(os.path.dirname(self.db_path), exist_ok=True)
            if not os.path.exists(self.db_path):
                with sqlite3.connect(self.db_path) as conn:
                    conn.execute("CREATE TABLE IF NOT EXISTS configurations (name TEXT PRIMARY KEY, config TEXT NOT NULL)")
            with sqlite3.connect(self.db_path) as conn:
                conn.execute("DELETE FROM configurations WHERE name = ?", (self.config_name,))
            self.finished.emit()
        except Exception as e:
            self.error.emit(str(e))

# Worker for refreshing config list
class RefreshConfigWorker(QObject):
    finished = pyqtSignal(list)
    error = pyqtSignal(str)

    def __init__(self, db_path):
        super().__init__()
        self.db_path = db_path

    def run(self):
        try:
            os.makedirs(os.path.dirname(self.db_path), exist_ok=True)
            if not os.path.exists(self.db_path):
                with sqlite3.connect(self.db_path) as conn:
                    conn.execute("CREATE TABLE IF NOT EXISTS configurations (name TEXT PRIMARY KEY, config TEXT NOT NULL)")
            with sqlite3.connect(self.db_path) as conn:
                cursor = conn.execute("SELECT name, config FROM configurations")
                configs = [(row[0], json.loads(row[1])["description"]) for row in cursor.fetchall()]
            self.finished.emit(configs)
        except Exception as e:
            self.error.emit(str(e))


def resource_path(relative_path):
    if hasattr(sys, '_MEIPASS'):
        return os.path.join(sys._MEIPASS, relative_path)
    else:
        return os.path.join(os.path.dirname(__file__), relative_path)

# Main application window
class ZylthraApp(QMainWindow):  
    def __init__(self):
        super().__init__()
        self.setWindowTitle("Zylthra")
        self.setGeometry(100, 100, 950, 750)
        self.setWindowIcon(QIcon(resource_path("resources/zylthra.ico")))
        self.datallm = None
        self.columns = []
        self.thread = None
        self.version_thread = None
        self.worker = None
        
        # Set default output directory based on OS
        system = platform.system()
        app_name = "Zylthra"
        if system == "Windows":
            # Use AppData\Roaming on Windows
            base_dir = os.getenv("APPDATA")  # Typically C:\Users\<Username>\AppData\Roaming
            self.default_output_dir = os.path.join(base_dir, app_name, "Generated")
        elif system == "Darwin":  # macOS
            # Use ~/Library/Application Support on macOS
            base_dir = os.path.expanduser("~/Library/Application Support")
            self.default_output_dir = os.path.join(base_dir, app_name, "Generated")
        elif system == "Linux":
            # Use ~/.config on Linux
            base_dir = os.path.expanduser("~/.config")
            self.default_output_dir = os.path.join(base_dir, app_name, "Generated")
        else:
            # Fallback for other OSes (unlikely, but safe)
            base_dir = os.path.expanduser("~")
            self.default_output_dir = os.path.join(base_dir, app_name, "Generated")

        # Set database path (also move to OS-specific location)
        if system == "Windows":
            self.db_path = os.path.join(os.getenv("APPDATA"), app_name, "database.db")
        elif system == "Darwin":
            self.db_path = os.path.join(os.path.expanduser("~/Library/Application Support"), app_name, "database.db")
        elif system == "Linux":
            self.db_path = os.path.join(os.path.expanduser("~/.config"), app_name, "database.db")
        else:
            self.db_path = os.path.join(os.path.expanduser("~"), app_name, "database.db")

        self.ensure_directory_and_db()
        self.init_ui()
        if self.auto_update_check.isChecked():
            self.check_for_updates()

    def load_settings(self):
        with sqlite3.connect(self.db_path) as conn:
            cursor = conn.execute("SELECT auto_check_updates FROM settings WHERE id = 1")
            result = cursor.fetchone()
            return result[0] if result else 1
    
    def check_for_updates(self):
        if self.version_thread and self.version_thread.isRunning():
            return
        self.status_label.setText("Status: Checking for updates...")
        self.version_thread = QThread()
        self.version_checker = VersionChecker()
        self.version_checker.moveToThread(self.version_thread)
        self.thread.started.connect(self.version_checker.run)
        self.version_checker.update_available.connect(self.show_update_notification)
        self.version_checker.error_occurred.connect(self.show_error_notification)
        self.version_thread.finished.connect(self.cleanup_version_thread)
        self.version_thread.start()

    def cleanup_version_thread(self):
        if self.version_thread:
            self.version_thread.quit()
            self.version_thread.wait()
            self.version_thread = None
            self.version_checker = None

    def show_update_notification(self, new_version, url):
        msg = QMessageBox(self)
        msg.setWindowTitle("Update Available")
        msg.setText(f"A new version ({new_version}) is available!")
        msg.setInformativeText(f"Current version: {CURRENT_VERSION}\nVisit {url} to download.")
        msg.setStandardButtons(QMessageBox.StandardButton.Ok | QMessageBox.StandardButton.Ignore)
        msg.setDefaultButton(QMessageBox.StandardButton.Ok)
        msg.setStyleSheet("""
            QMessageBox { 
                background-color: #282828; 
                border: 1px solid #646496; 
            }
            QMessageBox QLabel { 
                color: #C8C8C8; 
            }
            QPushButton { 
                background-color: #646496; 
                color: #C8C8C8; 
                border: none; 
                padding: 5px 15px; 
            }
            QPushButton:hover { 
                background-color: #7878A0; 
            }
            QPushButton:pressed { 
                background-color: #505078; 
            }
        """)
        reply = msg.exec()
        if reply == QMessageBox.StandardButton.Ok:
            webbrowser.open(url)
        self.status_label.setText("Status: Idle")
        self.cleanup_version_thread()

    def show_error_notification(self, error_message):
        msg = QMessageBox(self)
        msg.setWindowTitle("Update Check Failed")
        msg.setText("Unable to check for updates.")
        msg.setInformativeText(error_message)
        msg.setStandardButtons(QMessageBox.StandardButton.Ok)
        msg.setStyleSheet("""
            QMessageBox { 
                background-color: #282828; 
                border: 1px solid #646496; 
            }
            QMessageBox QLabel { 
                color: #C8C8C8; 
            }
            QPushButton { 
                background-color: #646496; 
                color: #C8C8C8; 
                border: none; 
                padding: 5px 15px; 
            }
            QPushButton:hover { 
                background-color: #7878A0; 
            }
            QPushButton:pressed { 
                background-color: #505078; 
            }
        """)
        msg.exec()
        self.status_label.setText("Status: Idle")
        self.cleanup_version_thread()

    def ensure_directory_and_db(self):
        # Ensure the directories exist
        os.makedirs(os.path.dirname(self.db_path), exist_ok=True)
        os.makedirs(self.default_output_dir, exist_ok=True)
        
        # Rest of the method remains unchanged
        with sqlite3.connect(self.db_path) as conn:
            conn.execute("CREATE TABLE IF NOT EXISTS configurations (name TEXT PRIMARY KEY, config TEXT NOT NULL)")
            conn.execute("""
                CREATE TABLE IF NOT EXISTS settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    auto_check_updates INTEGER NOT NULL DEFAULT 1
                )
            """)
            conn.execute("INSERT OR IGNORE INTO settings (id) VALUES (1)")
    
    def load_settings(self):
        with sqlite3.connect(self.db_path) as conn:
            cursor = conn.execute("SELECT auto_check_updates FROM settings WHERE id = 1")
            result = cursor.fetchone()
            if result is not None:
                return {"auto_check_updates": bool(result[0])}
            return {"auto_check_updates": True}
    
    def init_ui(self):
        central_widget = QWidget()
        self.setCentralWidget(central_widget)
        main_layout = QVBoxLayout(central_widget)
        main_layout.setSpacing(15)

        tabs = QTabWidget()
        tabs.setStyleSheet("QTabWidget::pane { border: 0; } QTabBar::tab { background: #404040; color: #C8C8C8; padding: 8px 15px; } "
                           "QTabBar::tab:selected { background: #646496; }")
        main_layout.addWidget(tabs)

        # Generator Tab
        generator_widget = QWidget()
        generator_layout = QVBoxLayout(generator_widget)
        generator_layout.setContentsMargins(10, 10, 10, 10)
        tabs.addTab(generator_widget, "Generator")

        # Top Buttons
        top_buttons_layout = QHBoxLayout()
        top_buttons_layout.addStretch()
        self.save_config_btn = QPushButton("Save Configuration")
        self.save_config_btn.clicked.connect(self.save_config)
        self.save_config_btn.setStyleSheet("QPushButton { background: #646496; padding: 5px; } "
                                           "QPushButton:hover { background: #7878A0; }")
        self.clear_all_btn = QPushButton("Clear All Fields")
        self.clear_all_btn.clicked.connect(self.clear_all_fields)
        self.clear_all_btn.setStyleSheet("QPushButton { background: #A94444; padding: 5px; } "
                                         "QPushButton:hover { background: #CC5555; }")
        top_buttons_layout.addWidget(self.clear_all_btn)
        top_buttons_layout.addWidget(self.save_config_btn)
        generator_layout.addLayout(top_buttons_layout)

        # Generate and Terminate Buttons
        button_layout = QHBoxLayout()
        self.generate_button = QPushButton("Generate Dataset")
        self.generate_button.setStyleSheet("QPushButton { background: #646496; padding: 10px; } "
                                           "QPushButton:hover { background: #7878A0; } "
                                           "QPushButton:pressed { background: #505078; }")
        self.generate_button.clicked.connect(self.start_generation)
        button_layout.addWidget(self.generate_button)

        self.terminate_button = QPushButton("Terminate Generation")
        self.terminate_button.setStyleSheet("QPushButton { background: #A94444; padding: 10px; } "
                                            "QPushButton:hover { background: #CC5555; } "
                                            "QPushButton:pressed { background: #883333; }")
        self.terminate_button.clicked.connect(self.terminate_generation)
        self.terminate_button.setVisible(False)
        button_layout.addWidget(self.terminate_button)
        generator_layout.addLayout(button_layout)

        # Progress Bar
        self.progress_bar = QProgressBar()
        self.progress_bar.setVisible(False)
        self.progress_bar.setStyleSheet("QProgressBar { border: 1px solid #646496; background: #404040; } "
                                        "QProgressBar::chunk { background: #A0A0C8; }")
        generator_layout.addWidget(self.progress_bar)

        scroll = QScrollArea()
        scroll_widget = QWidget()
        scroll_layout = QVBoxLayout(scroll_widget)
        scroll_layout.setSpacing(10)
        scroll.setWidget(scroll_widget)
        scroll.setWidgetResizable(True)
        scroll.setStyleSheet("QScrollArea { border: none; }")
        generator_layout.addWidget(scroll)

        # API Key Group
        api_group = self.create_group("API Configuration")
        api_layout = QHBoxLayout()
        api_label = QLabel("DataLLM API Key:")
        self.api_input = QLineEdit("zpka_XXXXX")
        self.api_input.setPlaceholderText("Enter your API key")
        self.api_input.setMinimumWidth(200)
        info_btn = QPushButton()
        info_btn.setIcon(qta.icon('fa5s.info-circle', color='#C8C8C8'))
        info_btn.setFixedSize(24, 24)
        info_btn.setStyleSheet("QPushButton { background: transparent; border: none; }")
        info_btn.enterEvent = lambda event: self.show_api_info(event, info_btn)
        info_btn.leaveEvent = lambda event: QToolTip.hideText()
        info_btn.clicked.connect(lambda: webbrowser.open("https://data.mostly.ai/docs/routes#overview"))
        api_layout.addWidget(api_label)
        api_layout.addWidget(self.api_input)
        api_layout.addWidget(info_btn)
        api_group.setLayout(api_layout)
        scroll_layout.addWidget(api_group)

        # Dataset Description Group
        desc_group = self.create_group("Dataset Description")
        desc_layout = QHBoxLayout()
        desc_label = QLabel("Description:")
        self.desc_input = QLineEdit("Sample Dataset Description")
        self.desc_input.setPlaceholderText("Describe your dataset")
        self.desc_input.setMinimumWidth(300)
        desc_layout.addWidget(desc_label)
        desc_layout.addWidget(self.desc_input)
        desc_group.setLayout(desc_layout)
        scroll_layout.addWidget(desc_group)

        # Columns Group
        self.columns_group = self.create_group("Columns Configuration")
        columns_layout = QVBoxLayout()
        columns_header_layout = QHBoxLayout()
        columns_title = QLabel("Columns Configuration")
        columns_title.setStyleSheet("font-size: 14px; font-weight: bold;")
        self.add_column_btn = QPushButton()
        self.add_column_btn.setIcon(qta.icon('fa5s.plus', color='#C8C8C8'))
        self.add_column_btn.setFixedSize(24, 24)
        self.add_column_btn.setStyleSheet("QPushButton { background: #646496; } "
                                          "QPushButton:hover { background: #7878A0; }")
        self.add_column_btn.clicked.connect(self.add_column)
        columns_header_layout.addWidget(columns_title)
        columns_header_layout.addStretch()
        columns_header_layout.addWidget(self.add_column_btn)
        columns_layout.addLayout(columns_header_layout)

        self.columns_layout = QVBoxLayout()
        self.no_columns_label = QLabel("There are no columns added.")
        self.no_columns_label.setStyleSheet("color: #C8C8C8; font-style: italic;")
        self.no_columns_label.setVisible(False)
        columns_layout.addWidget(self.no_columns_label)
        columns_layout.addLayout(self.columns_layout)
        self.columns_group.setLayout(columns_layout)
        scroll_layout.addWidget(self.columns_group)
        self.add_column()

        # Rows Group
        rows_group = self.create_group("Rows Configuration")
        row_layout = QHBoxLayout()
        row_label = QLabel("Number of Rows:")
        self.row_combo = QComboBox()
        self.row_combo.addItems(["10", "100", "1000", "5000", "10000", "50000"])
        self.custom_row_check = QCheckBox("Custom")
        self.custom_row_input = QLineEdit("500")
        self.custom_row_input.setEnabled(False)
        self.custom_row_input.setFixedWidth(100)
        self.custom_row_check.toggled.connect(self.toggle_custom_rows)
        row_layout.addWidget(row_label)
        row_layout.addWidget(self.row_combo)
        row_layout.addWidget(self.custom_row_check)
        row_layout.addWidget(self.custom_row_input)
        rows_group.setLayout(row_layout)
        scroll_layout.addWidget(rows_group)

        # Advanced Options Group
        adv_group = self.create_group("Advanced Options")
        adv_layout = QVBoxLayout()

        temp_layout = QHBoxLayout()
        temp_label = QLabel("Temperature (0.0-1.0):")
        self.temp_slider = QSlider(Qt.Orientation.Horizontal)
        self.temp_slider.setRange(0, 100)
        self.temp_slider.setValue(50)
        temp_layout.addWidget(temp_label)
        temp_layout.addWidget(self.temp_slider)
        adv_layout.addLayout(temp_layout)

        model_layout = QHBoxLayout()
        model_label = QLabel("Model:")
        self.model_combo = QComboBox()
        self.model_combo.addItems([
            "default", 
            "mostlyai/datallm-v2-mistral-7b-v0.1", 
            "mostlyai/datallm-v2-mixtral-8x7b-v0.1", 
            "mostlyai/datallm-v2-meta-llama-3-8b"
        ])
        model_layout.addWidget(model_label)
        model_layout.addWidget(self.model_combo)
        adv_layout.addLayout(model_layout)

        iter_layout = QHBoxLayout()
        iter_label = QLabel("Max Iterations:")
        self.iter_slider = QSlider(Qt.Orientation.Horizontal)
        self.iter_slider.setRange(1, 5)
        self.iter_slider.setValue(2)
        iter_layout.addWidget(iter_label)
        iter_layout.addWidget(self.iter_slider)
        adv_layout.addLayout(iter_layout)

        adv_group.setLayout(adv_layout)
        scroll_layout.addWidget(adv_group)

        # Output Options Group
        output_group = self.create_group("Output Options")
        output_layout = QVBoxLayout()
        file_layout = QHBoxLayout()
        file_label = QLabel("CSV Filename:")
        self.file_input = QLineEdit("Synthetic_Dataset")
        self.file_input.setPlaceholderText("Enter filename")
        self.file_input.setMinimumWidth(200)
        self.timestamp_check = QCheckBox("Include Timestamp")
        self.timestamp_check.setChecked(True)
        file_layout.addWidget(file_label)
        file_layout.addWidget(self.file_input)
        file_layout.addWidget(self.timestamp_check)
        output_layout.addLayout(file_layout)

        save_layout = QHBoxLayout()
        save_label = QLabel("Save Location:")
        self.save_path = QLineEdit(self.default_output_dir)
        self.save_button = QPushButton("Browse")
        self.save_button.clicked.connect(self.browse_save_location)
        self.save_button.setStyleSheet("QPushButton { background: #646496; padding: 5px; } "
                                       "QPushButton:hover { background: #7878A0; }")
        save_layout.addWidget(save_label)
        save_layout.addWidget(self.save_path)
        save_layout.addWidget(self.save_button)
        output_layout.addLayout(save_layout)

        self.id_check = QCheckBox("Include ID Column")
        self.id_check.setChecked(True)
        output_layout.addWidget(self.id_check)

        output_group.setLayout(output_layout)
        scroll_layout.addWidget(output_group)

        # Configurations Tab
        config_widget = QWidget()
        config_layout = QVBoxLayout(config_widget)
        tabs.addTab(config_widget, "Configurations")

        config_list_group = self.create_group("Saved Configurations")
        config_list_layout = QVBoxLayout()
        self.config_list = QListWidget()
        self.config_list.itemDoubleClicked.connect(self.load_config_from_list)
        config_list_layout.addWidget(self.config_list)
        config_list_group.setLayout(config_list_layout)
        config_layout.addWidget(config_list_group)

        config_btn_layout = QHBoxLayout()
        self.load_config_btn = QPushButton("Load Configuration")
        self.load_config_btn.clicked.connect(self.load_selected_config)
        self.load_config_btn.setStyleSheet("QPushButton { background: #646496; padding: 5px; } "
                                           "QPushButton:hover { background: #7878A0; }")
        self.delete_config_btn = QPushButton("Delete Configuration")
        self.delete_config_btn.clicked.connect(self.delete_selected_config)
        self.delete_config_btn.setStyleSheet("QPushButton { background: #A94444; padding: 5px; } "
                                             "QPushButton:hover { background: #CC5555; }")
        config_btn_layout.addStretch()
        config_btn_layout.addWidget(self.load_config_btn)
        config_btn_layout.addWidget(self.delete_config_btn)
        config_layout.addLayout(config_btn_layout)

        # Settings Tab
        settings_widget = QWidget()
        settings_layout = QVBoxLayout(settings_widget)
        tabs.addTab(settings_widget, "Settings")

        settings_group = self.create_group("Application Settings")
        settings_group_layout = QVBoxLayout()
        
        # Auto Check Updates Setting
        update_layout = QHBoxLayout()
        update_label = QLabel("Auto Check for Updates:")
        self.auto_update_check = QCheckBox()
        settings = self.load_settings()
        self.auto_update_check.setChecked(settings["auto_check_updates"])  # Load from DB
        self.auto_update_check.setStyleSheet("QCheckBox::indicator { width: 16px; height: 16px; }"
                                            "QCheckBox::indicator:unchecked { background: #404040; border: 1px solid #646496; }"
                                            "QCheckBox::indicator:checked { background: #646496; border: 1px solid #7878A0; }")
        self.auto_update_check.stateChanged.connect(self.save_settings)
        update_layout.addWidget(update_label)
        update_layout.addWidget(self.auto_update_check)
        update_layout.addStretch()
        settings_group_layout.addLayout(update_layout)

        settings_group.setLayout(settings_group_layout)
        settings_layout.addWidget(settings_group)
        settings_layout.addStretch()

        # Help Tab
        help_widget = QWidget()
        help_layout = QVBoxLayout(help_widget)
        tabs.addTab(help_widget, "Help")

        help_scroll = QScrollArea()
        help_content = QWidget()
        help_content_layout = QVBoxLayout(help_content)
        help_scroll.setWidget(help_content)
        help_scroll.setWidgetResizable(True)
        help_scroll.setStyleSheet("QScrollArea { border: none; }")
        help_layout.addWidget(help_scroll)

        help_text = QTextEdit()
        help_text.setReadOnly(True)
        help_text.setStyleSheet("QTextEdit { background: #353535; color: #C8C8C8; border: 1px solid #646496; padding: 10px; }")
        help_text.setHtml("""
            <h1>Zylthra Help & Documentation</h1>
            <p>Welcome to <b>Zylthra</b>, a powerful tool for generating synthetic datasets using the DataLLM API. This guide explains how to use every feature of the app.</p>

            <h2>Overview</h2>
            <p>Zylthra allows you to create custom synthetic datasets by defining columns, setting generation parameters, and saving configurations for reuse. The app operates in two main tabs: <b>Generator</b> for creating datasets and <b>Configurations</b> for managing saved setups.</p>

            <style>a {color: white; }</style>              
            <h2>Generator Tab</h2>
            <h3>1. API Configuration</h3>
            <ul>
                <li><b>DataLLM API Key</b>: Enter your API key from <a href="https://data.mostly.ai/docs/routes#overview">https://data.mostly.ai/docs/routes#overview</a>. Click the info button for API docs.</li>
            </ul>

            <h3>2. Dataset Description</h3>
            <ul>
                <li><b>Description</b>: Provide a brief description of your dataset (e.g., "Customer survey responses"). This guides the data generation.</li>
            </ul>

            <h3>3. Columns Configuration</h3>
            <ul>
                <li><b>Add Column</b>: Click the "+" button to add a column.</li>
                <li><b>Name</b>: Enter a unique name for the column (e.g., "Age").</li>
                <li><b>Prompt</b>: Define what data to generate (e.g., "A person’s age between 18 and 80").</li>
                <li><b>Type</b>: Select data type (string, integer, float, boolean, category, date, datetime).</li>
                <li><b>Max Tokens</b>: Set the max length of generated text (1-64).</li>
                <li><b>Regex</b>: Optional regex pattern to constrain the output (e.g., "[0-9]{2}" for two digits).</li>
                <li><b>Categories</b>: For "category" type, enter comma-separated values (e.g., "Yes, No").</li>
                <li><b>Remove</b>: Click the trash icon to delete a column. The "Generate Dataset" button disables if no columns remain.</li>
            </ul>

            <h3>4. Rows Configuration</h3>
            <ul>
                <li><b>Number of Rows</b>: Choose a preset (10, 100, etc.) or check "Custom" and enter a number (e.g., 500).</li>
            </ul>

            <h3>5. Advanced Options</h3>
            <ul>
                <li><b>Temperature</b>: Adjust creativity (0.0-1.0). Lower = more predictable, higher = more varied.</li>
                <li><b>Model</b>: Select a generation model (default, model1, model2).</li>
                <li><b>Max Iterations</b>: Set how many times to refine incomplete text (1-5).</li>
            </ul>

            <h3>6. Output Options</h3>
            <ul>
                <li><b>CSV Filename</b>: Name your output file (e.g., "MyData").</li>
                <li><b>Include Timestamp</b>: Check to append a timestamp (e.g., "MyData_20250320_123456").</li>
                <li><b>Save Location</b>: Set the output directory. Click "Browse" to change.</li>
                <li><b>Include ID Column</b>: Check to add an "id" column (1, 2, 3, ...).</li>
            </ul>

            <h3>7. Generating Data</h3>
            <ul>
                <li><b>Generate Dataset</b>: Click to start generation. The UI locks, a progress bar appears, and status updates in the footer.</li>
                <li><b>Terminate Generation</b>: Click to stop the process if needed.</li>
            </ul>

            <h3>8. Top Buttons</h3>
            <ul>
                <li><b>Save Configuration</b>: Save your current setup with a name.</li>
                <li><b>Clear All Fields</b>: Reset everything to defaults (confirms with a dialog).</li>
            </ul>

            <h2>Configurations Tab</h2>
            <ul>
                <li><b>Saved Configurations</b>: Lists all saved setups as "Name - Description".</li>
                <li><b>Load Configuration</b>: Select a config and click to load it (confirms with a dialog).</li>
                <li><b>Delete Configuration</b>: Select a config and click to delete it (confirms with a dialog).</li>
                <li><b>Double-Click</b>: Double-click a config to load it directly.</li>
            </ul>

            <h2>Tips</h2>
            <ul>
                <li>Ensure your API key is valid before generating.</li>
                <li>Use clear prompts for better data quality.</li>
                <li>Save frequently used configs to save time.</li>
                <li>Monitor the status bar for real-time feedback.</li>
            </ul>

            <h2>Support</h2>
            <p>For issues or suggestions, visit <a href="https://github.com/VoxDroid">github.com/VoxDroid</a> or visit the repository <a href="https://github.com/VoxDroid/Zylthra">github.com/VoxDroid/Zylthra</a>.</p>
        """)
        help_content_layout.addWidget(help_text)

        # Footer
        footer_layout = QHBoxLayout()
        self.status_label = QLabel("Status: Idle")
        self.status_label.setStyleSheet("color: #C8C8C8;")
        footer_layout.addWidget(self.status_label)
        footer_layout.addStretch()
        developed_by_label = QLabel(f"Developed by VoxDroid: <a href='https://github.com/VoxDroid' style='color: #646496;'>github.com/VoxDroid</a> | Version: {CURRENT_VERSION}")
        developed_by_label.setOpenExternalLinks(True)
        developed_by_label.setStyleSheet("color: #C8C8C8;")
        footer_layout.addWidget(developed_by_label)
        main_layout.addLayout(footer_layout)

        self.refresh_config_list()

    def create_group(self, title):
        group = QGroupBox(title)
        group.setStyleSheet("QGroupBox { border: 1px solid #646496; padding: 10px; background: #353535; } "
                            "QGroupBox::title { color: #C8C8C8; subcontrol-origin: margin; subcontrol-position: top left; padding: 0 5px; }")
        return group

    def show_api_info(self, event, button):
        QToolTip.showText(button.mapToGlobal(QPoint(0, button.height())),
                          "API Docs: https://data.mostly.ai/docs/routes#overview (Click to open)")

    def add_column(self):
        col_widget = QWidget()
        col_layout = QVBoxLayout(col_widget)
        col_layout.setSpacing(5)

        first_line = QHBoxLayout()
        name_label = QLabel("Name:")
        name_input = QLineEdit(f"Column_{len(self.columns) + 1}")
        name_input.setPlaceholderText("Column name")
        name_input.setMinimumWidth(200)
        prompt_label = QLabel("Prompt:")
        prompt_input = QLineEdit("Sample Prompt")
        prompt_input.setPlaceholderText("Enter prompt")
        prompt_input.setMinimumWidth(300)
        first_line.addWidget(name_label)
        first_line.addWidget(name_input, stretch=1)
        first_line.addWidget(prompt_label)
        first_line.addWidget(prompt_input, stretch=1)
        col_layout.addLayout(first_line)

        second_line = QHBoxLayout()
        dtype_label = QLabel("Type:")
        dtype_combo = QComboBox()
        dtype_combo.addItems(["string", "integer", "float", "boolean", "category", "date", "datetime"])
        max_tokens_label = QLabel("Max Tokens:")
        max_tokens_input = QLineEdit("32")
        max_tokens_input.setPlaceholderText("1-64")
        max_tokens_input.setFixedWidth(60)
        regex_label = QLabel("Regex:")
        regex_input = QLineEdit("")
        regex_input.setPlaceholderText("Optional regex")
        regex_input.setMinimumWidth(120)
        category_label = QLabel("Categories:")
        category_input = QLineEdit("")
        category_input.setPlaceholderText("Comma-separated categories")
        category_input.setMinimumWidth(150)
        
        is_category = dtype_combo.currentText() == "category"
        category_label.setVisible(is_category)
        category_input.setVisible(is_category)
        dtype_combo.currentTextChanged.connect(
            lambda text: [category_label.setVisible(text == "category"), category_input.setVisible(text == "category")]
        )

        remove_btn = QPushButton()
        remove_btn.setIcon(qta.icon('fa5s.trash', color='#C8C8C8'))
        remove_btn.setFixedSize(24, 24)
        remove_btn.setStyleSheet("QPushButton { background: #A94444; } "
                                 "QPushButton:hover { background: #CC5555; }")
        remove_btn.clicked.connect(lambda: self.remove_column(col_widget))

        second_line.addWidget(dtype_label)
        second_line.addWidget(dtype_combo)
        second_line.addWidget(max_tokens_label)
        second_line.addWidget(max_tokens_input)
        second_line.addWidget(regex_label)
        second_line.addWidget(regex_input)
        second_line.addWidget(category_label)
        second_line.addWidget(category_input)
        second_line.addWidget(remove_btn)
        second_line.addStretch()
        col_layout.addLayout(second_line)

        self.columns_layout.addWidget(col_widget)
        self.columns.append(col_widget)
        self.no_columns_label.setVisible(False)
        self.generate_button.setEnabled(True)

    def remove_column(self, widget):
        if widget in self.columns:
            self.columns.remove(widget)
            self.columns_layout.removeWidget(widget)
            widget.deleteLater()
            if not self.columns:
                self.no_columns_label.setVisible(True)
                self.generate_button.setEnabled(False)

    def toggle_custom_rows(self, checked):
        self.row_combo.setEnabled(not checked)
        self.custom_row_input.setEnabled(checked)

    def browse_save_location(self):
        folder = QFileDialog.getExistingDirectory(self, "Select Save Directory")
        if folder:
            self.save_path.setText(folder)

    def clear_all_fields(self):
        reply = QMessageBox.question(self, "Confirm Clear", "Reset all fields to default and clear columns?",
                                     QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No)
        if reply == QMessageBox.StandardButton.Yes:
            self.api_input.setText("zpka_XXXXX")
            self.desc_input.setText("Sample Dataset Description")
            for i in range(self.columns_layout.count()):
                self.columns_layout.itemAt(i).widget().deleteLater()
            self.columns.clear()
            self.no_columns_label.setVisible(True)
            self.generate_button.setEnabled(False)
            self.add_column()
            self.row_combo.setCurrentText("10")
            self.custom_row_check.setChecked(False)
            self.custom_row_input.setText("500")
            self.custom_row_input.setEnabled(False)
            self.temp_slider.setValue(50)
            self.model_combo.setCurrentText("default")
            self.iter_slider.setValue(2)
            self.file_input.setText("Synthetic_Dataset")
            self.timestamp_check.setChecked(True)
            self.save_path.setText(self.default_output_dir)
            self.id_check.setChecked(True)
            self.status_label.setText("Status: Fields cleared")

    def set_ui_enabled(self, enabled):
        self.api_input.setEnabled(enabled)
        self.desc_input.setEnabled(enabled)
        self.add_column_btn.setEnabled(enabled)
        for col_widget in self.columns:
            for i in range(col_widget.layout().count()):
                sub_layout = col_widget.layout().itemAt(i).layout()
                for j in range(sub_layout.count()):
                    widget = sub_layout.itemAt(j).widget()
                    if widget:
                        widget.setEnabled(enabled)
        self.row_combo.setEnabled(enabled)
        self.custom_row_check.setEnabled(enabled)
        self.custom_row_input.setEnabled(enabled and self.custom_row_check.isChecked())
        self.temp_slider.setEnabled(enabled)
        self.model_combo.setEnabled(enabled)
        self.iter_slider.setEnabled(enabled)
        self.file_input.setEnabled(enabled)
        self.timestamp_check.setEnabled(enabled)
        self.save_path.setEnabled(enabled)
        self.save_button.setEnabled(enabled)
        self.id_check.setEnabled(enabled)
        self.save_config_btn.setEnabled(enabled)
        self.clear_all_btn.setEnabled(enabled)
        self.load_config_btn.setEnabled(enabled)
        self.delete_config_btn.setEnabled(enabled)

    def start_generation(self):
        self.status_label.setText("Status: Validating generation parameters...")
        self.set_ui_enabled(False)
        self.thread = QThread()
        columns_data = [
            {
                "name": col_widget.layout().itemAt(0).layout().itemAt(1).widget().text(),
                "prompt": col_widget.layout().itemAt(0).layout().itemAt(3).widget().text(),
                "dtype": col_widget.layout().itemAt(1).layout().itemAt(1).widget().currentText(),
                "max_tokens": col_widget.layout().itemAt(1).layout().itemAt(3).widget().text(),
                "regex": col_widget.layout().itemAt(1).layout().itemAt(5).widget().text(),
                "categories": col_widget.layout().itemAt(1).layout().itemAt(7).widget().text()
            } for col_widget in self.columns
        ]
        self.worker = StartGenerationWorker(
            self.api_input.text().strip(), self.desc_input.text(), columns_data,
            self.custom_row_input.text(), self.row_combo.currentText(), self.custom_row_check.isChecked(),
            self.temp_slider.value(), self.model_combo.currentText(), self.iter_slider.value(), self.id_check.isChecked()
        )
        self.worker.moveToThread(self.thread)
        self.thread.started.connect(self.worker.run)
        self.worker.start.connect(self.on_start_generation)
        self.worker.error.connect(self.on_start_generation_error)
        self.thread.start()

    def on_start_generation(self, params):
        self.cleanup_thread()
        self.status_label.setText("Status: Generating dataset...")
        self.generate_button.setVisible(False)
        self.terminate_button.setVisible(True)
        self.progress_bar.setVisible(True)
        self.progress_bar.setRange(0, params["data_rows"])
        self.progress_bar.setValue(0)

        self.thread = QThread()
        self.worker = GeneratorWorker(
            params["datallm"], params["data_rows"], params["data_description"], params["columns"],
            params["max_iterations"], params["include_id"], params["temperature"], params["model"]
        )
        self.worker.moveToThread(self.thread)
        self.thread.started.connect(self.worker.run)
        self.worker.progress.connect(self.update_progress)
        self.worker.finished.connect(self.on_generation_finished)
        self.worker.error.connect(self.on_generation_error)
        self.thread.start()

    def on_start_generation_error(self, error_msg):
        self.cleanup_thread()
        self.set_ui_enabled(True)
        self.status_label.setText("Status: Idle")
        QMessageBox.critical(self, "Error", error_msg)

    def terminate_generation(self):
        if self.worker:
            self.worker.stop()
        self.on_generation_error("Generation terminated by user.")

    def update_progress(self, value):
        self.progress_bar.setValue(value)

    def on_generation_finished(self, synthetic_data):
        self.cleanup_thread()
        self.save_dataset(synthetic_data)
        self.set_ui_enabled(True)
        self.generate_button.setVisible(True)
        self.terminate_button.setVisible(False)
        self.progress_bar.setVisible(False)
        self.status_label.setText("Status: Dataset generated and saved")
        QMessageBox.information(self, "Success", "Dataset generated and saved successfully!")

    def on_generation_error(self, error_msg):
        self.cleanup_thread()
        self.set_ui_enabled(True)
        self.generate_button.setVisible(True)
        self.terminate_button.setVisible(False)
        self.progress_bar.setVisible(False)
        self.status_label.setText("Status: Idle")
        QMessageBox.critical(self, "Error", f"Failed to generate dataset: {error_msg}")

    def cleanup_thread(self):
        if self.thread:
            self.thread.quit()
            self.thread.wait()
            self.thread = None
            self.worker = None

    def save_dataset(self, synthetic_data):
        timestamp = datetime.now().strftime("%Y%m%d_%H%M%S") if self.timestamp_check.isChecked() else ""
        filename = f"{self.file_input.text()}{f'_{timestamp}' if timestamp else ''}.csv"
        save_path = os.path.join(self.save_path.text(), filename)
        os.makedirs(os.path.dirname(save_path), exist_ok=True)
        synthetic_data.to_csv(save_path, index=False)
        print(f"Dataset saved at: {save_path}")

    def get_config(self):
        config = {
            "api_key": self.api_input.text(),
            "description": self.desc_input.text(),
            "columns": [
                {
                    "name": col_widget.layout().itemAt(0).layout().itemAt(1).widget().text(),
                    "prompt": col_widget.layout().itemAt(0).layout().itemAt(3).widget().text(),
                    "dtype": col_widget.layout().itemAt(1).layout().itemAt(1).widget().currentText(),
                    "max_tokens": col_widget.layout().itemAt(1).layout().itemAt(3).widget().text(),
                    "regex": col_widget.layout().itemAt(1).layout().itemAt(5).widget().text(),
                    "categories": col_widget.layout().itemAt(1).layout().itemAt(7).widget().text()
                } for col_widget in self.columns
            ],
            "rows": self.custom_row_input.text() if self.custom_row_check.isChecked() else self.row_combo.currentText(),
            "custom_rows": self.custom_row_check.isChecked(),
            "temperature": self.temp_slider.value() / 100.0,
            "model": self.model_combo.currentText(),
            "max_iterations": self.iter_slider.value(),
            "filename": self.file_input.text(),
            "include_timestamp": self.timestamp_check.isChecked(),
            "save_path": self.save_path.text(),
            "include_id": self.id_check.isChecked()
        }
        return config

    def save_config(self):
        config_name, ok = QInputDialog.getText(self, "Save Configuration", "Enter configuration name:")
        if ok and config_name:
            self.status_label.setText("Status: Saving configuration...")
            self.set_ui_enabled(False)
            self.thread = QThread()
            self.worker = SaveConfigWorker(self.db_path, config_name, self.get_config())
            self.worker.moveToThread(self.thread)
            self.thread.started.connect(self.worker.run)
            self.worker.finished.connect(lambda: self.on_save_config_finished(config_name))
            self.worker.error.connect(self.on_save_config_error)
            self.thread.start()

    def on_save_config_finished(self, config_name):
        self.cleanup_thread()
        self.refresh_config_list()
        self.set_ui_enabled(True)
        self.status_label.setText("Status: Configuration saved")
        QMessageBox.information(self, "Success", f"Configuration '{config_name}' saved successfully!")

    def on_save_config_error(self, error_msg):
        self.cleanup_thread()
        self.set_ui_enabled(True)
        self.status_label.setText("Status: Idle")
        QMessageBox.critical(self, "Error", f"Failed to save configuration: {error_msg}")

    def load_config_from_list(self, item):
        self.load_config(item.text().split(" - ")[0])

    def load_selected_config(self):
        selected = self.config_list.currentItem()
        if selected:
            self.load_config(selected.text().split(" - ")[0])
        else:
            QMessageBox.warning(self, "Selection Error", "Please select a configuration to load.")

    def load_config(self, config_name):
        self.status_label.setText("Status: Loading configuration...")
        self.set_ui_enabled(False)
        self.thread = QThread()
        self.worker = LoadConfigWorker(self.db_path, config_name)
        self.worker.moveToThread(self.thread)
        self.thread.started.connect(self.worker.run)
        self.worker.finished.connect(self.on_load_config_finished)
        self.worker.error.connect(self.on_load_config_error)
        self.thread.start()

    def on_load_config_finished(self, config):
        reply = QMessageBox.question(self, "Confirm Load", f"Load configuration '{config['description']}'?",
                                     QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No)
        if reply == QMessageBox.StandardButton.Yes:
            self.api_input.setText(config["api_key"])
            self.desc_input.setText(config["description"])
            for i in range(self.columns_layout.count()):
                self.columns_layout.itemAt(i).widget().deleteLater()
            self.columns.clear()
            self.no_columns_label.setVisible(True)
            self.generate_button.setEnabled(False)
            for col_config in config["columns"]:
                self.add_column()
                col_widget = self.columns[-1]
                first_line = col_widget.layout().itemAt(0).layout()
                second_line = col_widget.layout().itemAt(1).layout()
                first_line.itemAt(1).widget().setText(col_config["name"])
                first_line.itemAt(3).widget().setText(col_config["prompt"])
                second_line.itemAt(1).widget().setCurrentText(col_config["dtype"])
                second_line.itemAt(3).widget().setText(col_config["max_tokens"])
                second_line.itemAt(5).widget().setText(col_config.get("regex", ""))
                second_line.itemAt(7).widget().setText(col_config.get("categories", ""))
                is_category = col_config["dtype"] == "category"
                second_line.itemAt(6).widget().setVisible(is_category)
                second_line.itemAt(7).widget().setVisible(is_category)
            self.row_combo.setCurrentText(config["rows"] if not config["custom_rows"] else "10")
            self.custom_row_check.setChecked(config["custom_rows"])
            self.custom_row_input.setText(config["rows"] if config["custom_rows"] else "500")
            self.temp_slider.setValue(int(config["temperature"] * 100))
            self.model_combo.setCurrentText(config["model"])
            self.iter_slider.setValue(config["max_iterations"])
            self.file_input.setText(config["filename"])
            self.timestamp_check.setChecked(config["include_timestamp"])
            self.save_path.setText(config["save_path"])
            self.id_check.setChecked(config["include_id"])
            self.status_label.setText("Status: Configuration loaded")
            QMessageBox.information(self, "Success", f"Configuration loaded successfully!")
        self.cleanup_thread()
        self.set_ui_enabled(True)

    def on_load_config_error(self, error_msg):
        self.cleanup_thread()
        self.set_ui_enabled(True)
        self.status_label.setText("Status: Idle")
        QMessageBox.critical(self, "Error", f"Failed to load configuration: {error_msg}")

    def delete_selected_config(self):
        selected = self.config_list.currentItem()
        if selected:
            config_name = selected.text().split(" - ")[0]
            reply = QMessageBox.question(self, "Confirm Delete", f"Delete configuration '{config_name}'?",
                                         QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No)
            if reply == QMessageBox.StandardButton.Yes:
                self.status_label.setText("Status: Deleting configuration...")
                self.set_ui_enabled(False)
                self.thread = QThread()
                self.worker = DeleteConfigWorker(self.db_path, config_name)
                self.worker.moveToThread(self.thread)
                self.thread.started.connect(self.worker.run)
                self.worker.finished.connect(lambda: self.on_delete_config_finished(config_name))
                self.worker.error.connect(self.on_delete_config_error)
                self.thread.start()
        else:
            QMessageBox.warning(self, "Selection Error", "Please select a configuration to delete.")

    def on_delete_config_finished(self, config_name):
        self.cleanup_thread()
        self.refresh_config_list()
        self.set_ui_enabled(True)
        self.status_label.setText("Status: Configuration deleted")
        QMessageBox.information(self, "Success", f"Configuration '{config_name}' deleted successfully!")

    def on_delete_config_error(self, error_msg):
        self.cleanup_thread()
        self.set_ui_enabled(True)
        self.status_label.setText("Status: Idle")
        QMessageBox.critical(self, "Error", f"Failed to delete configuration: {error_msg}")

    def refresh_config_list(self):
        self.status_label.setText("Status: Refreshing configuration list...")
        self.thread = QThread()
        self.worker = RefreshConfigWorker(self.db_path)
        self.worker.moveToThread(self.thread)
        self.thread.started.connect(self.worker.run)
        self.worker.finished.connect(self.on_refresh_config_finished)
        self.worker.error.connect(self.on_refresh_config_error)
        self.thread.start()

    def on_refresh_config_finished(self, configs):
        self.cleanup_thread()
        self.config_list.clear()
        for name, description in configs:
            self.config_list.addItem(f"{name} - {description}")
        self.status_label.setText("Status: Idle")

    def on_refresh_config_error(self, error_msg):
        self.cleanup_thread()
        self.status_label.setText("Status: Idle")
        QMessageBox.critical(self, "Error", f"Failed to refresh configuration list: {error_msg}")
        
    def save_settings(self):
        with sqlite3.connect(self.db_path) as conn:
            conn.execute("UPDATE settings SET auto_check_updates = ? WHERE id = 1",
                         (1 if self.auto_update_check.isChecked() else 0,))
           
def main():
    app = QApplication(sys.argv)
    set_dark_theme(app)
    window = ZylthraApp()
    window.show()
    sys.exit(app.exec())
            
if __name__ == "__main__":
    main()
